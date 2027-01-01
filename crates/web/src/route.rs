//! Hash routes. Pure parsing and formatting live here and are tested natively.
//! `use_route`, `navigate`, and the scroll helpers wrap the browser.
//!
//! Grammar (the hash always starts with `#/`):
//!
//! ```text
//! #/                                 Home
//! #/search?q=..&kind=spell&source=core-rulebook&facet=school:evocation
//!                                    `kind`, `source` and `facet` repeat. One of two pairs limits
//!                                    the search to the references of an entry (#1012):
//!                                    `mentions=<entry id>` to the entries that refer to it,
//!                                    `mentioned-in=<entry id>` to those that it refers to
//! #/browse (Home)                    #/browse/kind/<slug>     #/browse/source/<id>
//! #/books                            the books in priority tiers, oldest first inside each tier
//!                                    (one order; `#/books?sort=..` and `#/browse/books` are
//!                                    legacy addresses that the router replaces with `#/books`)
//! #/books/manage                     Manage books: the presets and one checkbox per book
//!                                    (`#/books/active` is the old address and still parses)
//! #/browse/book/<source>?c=~<chapter>&a=<row anchor>
//!                                    a book's contents, with one row marked: the chapter page's
//!                                    id and the row's stable anchor (`a` is absent for the chapter
//!                                    row itself). `?c=3.2`, the 1-based position in the tree, is
//!                                    the old form and still opens the row it named
//! #/browse/book/<source>/<chapter>    one chapter page; the id is the anchor or title slug
//! #/spells                           #/spells/<class>         #/spells/<class>/<level>
//! #/forms/<spell>?facet=size:medium&name=wolf   #/forms/<spell>/<entry id>
//! #/feats/chains                     feats that unlock others
//! #/entry/<entry id>?a=<anchor>&book=<source>&s=<section>   an entry, with the book it was
//!                                    read from; `s` is a class page's section (`features`,
//!                                    `options`, `archetypes`, `spells`), which jumps to it (#170).
//!                                    On `s=options` (#739): `group=<option group slug>`,
//!                                    `find=<name text>`, `source=<book id>`, `level=<n>`.
//!                                    On a race page (#1104): `replaces=<trait>` narrows the list
//!                                    of alternate traits, and each `pick=<id>` of a shared link
//!                                    is one of them that is chosen
//! #/bookmarks                        #/collection/<id>   old addresses: they open Home
//! #/quick                            Tools: worksheets and rules for use during play
//! #/quick/attack-routine?weapon=<entry id>   the tool with the form of that weapon open; the
//!                                    form takes the request out of the address when it closes
//! #/settings[?section=updates]       #/settings/diagnostics       #/legal
//! ```

use cast_iron_schema::books::ContentsRow;
use cast_iron_schema::price::{PRICE_BANDS, price_band_named};
use cast_iron_schema::{ChallengeRating, EntryId, EntryKind};
use leptos::prelude::*;

use crate::book_source::{Retirement, aliased_book_source, retirement};
use crate::class_sections::Section;
use crate::focus_guard::{FocusTicket, Verdict, focus_main};
use crate::js;
use crate::linked::{Linked, Way};
use crate::picks::MAX_IN_LINK;
use crate::quick_reference::Place as QuickPlace;
use crate::reading_place::{self, Place};
use crate::restore::{Control, Restore, Target, is_page_key};
use crate::views::book_tier::Tier;
use crate::views::option_list::settle_holds;
use std::cell::{Cell, RefCell};

/// The choices of a class page's lists. The archetype list's (`?keep=arcane-bond&with=ref/arc-wizard/x`)
/// are the features to keep, in the order chosen, and the one archetype to combine with. The
/// Options section's are in [`OptionChoice`]. They are the route's, like the schools of a spell
/// list: a choice is a history entry that the page reads without being rebuilt (#170, part D;
/// #739).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ArchFilter {
    /// Heading anchors of the class's features, as the corpus writes them.
    pub keep: Vec<String>,
    pub with: Option<EntryId>,
    /// The Options section's group and filters. Boxed: a route is copied everywhere, and the
    /// choices are used on one page.
    pub options: Box<OptionChoice>,
    /// The picks and list filter of a race or class page. Boxed for the same reason.
    pub cart: Box<CartChoice>,
}

impl ArchFilter {
    /// Whether the archetype list has no choice. The Options section's choices are no part of it.
    pub fn is_empty(&self) -> bool {
        self.keep.is_empty() && self.with.is_none()
    }
}

/// The Options section's choices (`?s=options&group=rogue-talent&find=bleed&source=core-rulebook`):
/// the option group that is shown, the text of the name field, one book and one level. All empty
/// is the class's first group with nothing narrowed (#739).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OptionChoice {
    /// The slug of the group in `option-groups.json`. An unknown slug shows the first group.
    pub group: Option<String>,
    /// The name field, as typed.
    pub find: String,
    /// The publication id of the one book the list is narrowed to.
    pub source: Option<String>,
    /// The one printed level the list is narrowed to, for a group whose options print one.
    pub level: Option<u8>,
}

/// The cart on a race or class page (#1104, #1105).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CartChoice {
    /// The standard trait that the list is narrowed to, by its heading key without `trait-`.
    pub replaces: Option<String>,
    /// Limit the class list to what fits the picks.
    pub fits: bool,
    /// A race settles these into its saved record. A class keeps them in the address.
    pub picks: Vec<String>,
}

impl OptionChoice {
    /// Whether a filter narrows the list. The group is a place, not a filter.
    pub fn narrows(&self) -> bool {
        !self.find.trim().is_empty() || self.source.is_some() || self.level.is_some()
    }
}

/// The lists of rules that are categories of their own without being a kind (#1168). The address
/// names the list, not the page that links to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuleListPage {
    Rituals,
    MonsterRules,
}

impl RuleListPage {
    pub const ALL: [Self; 2] = [Self::Rituals, Self::MonsterRules];

    fn slug(self) -> &'static str {
        match self {
            Self::Rituals => "occult-rituals",
            Self::MonsterRules => "monster-rules",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Route {
    Home,
    Forms {
        spell: crate::forms::Spell,
        facets: Vec<(String, String)>,
        name: String,
    },
    Form {
        spell: crate::forms::Spell,
        id: EntryId,
    },
    /// A list of rules, with the choices of its menus and the text of its name field.
    RuleList {
        list: RuleListPage,
        facets: Vec<(String, String)>,
        name: String,
    },
    Search {
        q: String,
        kinds: Vec<EntryKind>,
        sources: Vec<String>,
        facets: Vec<(String, String)>,
        /// Only the entries that refer to one entry (`mentions=<entry id>`), or that it refers to
        /// (`mentioned-in=<entry id>`). `None` only when the address has neither pair.
        linked: Option<Linked>,
        /// The folded Book sections row is open (`sections=1`). It rides on the history entry so
        /// that Back from a section returns with the row open. Any new query or filter writes a
        /// route without it, so the row folds again.
        sections: bool,
    },
    /// A kind's A to Z list. `letter` selects one letter group; `None` shows the first group.
    /// `facets` narrow the list in place, with the same `facet=field:value` pairs as search.
    /// `source` limits the list to one publication, so a book page can link its kinds.
    BrowseKind {
        kind: EntryKind,
        /// The open group. In name order it is a letter, in rating order a rating.
        group: Option<GroupKey>,
        facets: Vec<(String, String)>,
        source: Option<String>,
        /// The text of the name field, as typed (`?name=`). Empty is no name filter.
        name: String,
        /// The order of the list (`?sort=`). Only a kind with ratings or prices offers another
        /// than the name (`categories::list_order_of`).
        sort: ListSort,
        /// Search the visible stat block rows instead of creature names.
        stat_blocks: bool,
        /// The creature list that adds to the encounter, at `#/quick/encounter/creatures`.
        adds: bool,
    },
    /// Kept for old links. A library that has `books.json` shows the book view here.
    BrowseSource(String),
    /// The publication directory, each a doorway into its contents, in priority tiers.
    Books {
        /// The text of the `Find a book` field, as typed (`?q=`). Empty is no search.
        find: String,
    },
    /// Manage books: the presets and one checkbox per book. It is a route, so a reload and
    /// Back stay in it and Settings can link to it. The Books tab stays highlighted.
    BooksManage {
        /// The group whose books are open (`#/books/manage/adventures`).
        group: Option<Tier>,
        /// The text of the `Find a book` field, as typed (`?q=`). Empty is no search.
        find: String,
    },
    /// A shared book set (#408): `#/books/manage?set=<code>`. The page is Manage books, which
    /// asks before it changes anything; the route only carries the code. The text is the code as
    /// written, so a typo is the page's to report, not the router's. Links made while the section
    /// sat on Books (`#/books?set=<code>`) still parse to this route, and the router rewrites
    /// their address to the canonical one.
    BooksSet(String),
    /// An old address of a book that the corpus deleted and that has no replacement (a blog
    /// post, a comic issue). The page is Books with a plain line on top that says so, and the
    /// route only carries the id the address named.
    BookRemoved(String),
    /// One book's contents in original chapter order. `chapter` is the row that the address
    /// marks. New addresses name it by identity, which a pin does not move; an old one holds its
    /// position in the tree (`c=3.2`) and the page resolves it.
    Book {
        source: String,
        chapter: Option<ContentsRow>,
    },
    /// One kind of a book, on the page of the book (#1014): the open part of its strip, the text of
    /// its find field and its order. The part that opens first has the address of [`Route::Book`].
    BookKind {
        source: String,
        kind: EntryKind,
        name: String,
        sort: ListSort,
    },
    /// One chapter page of a book. `chapter` is the permanent id: the chapter's anchor or a
    /// slug of its printed title, never its row number. `#/books/<source>/<chapter>` parses
    /// here too, so a hand-written address in the issue's shape still opens the page.
    BookChapter {
        source: String,
        chapter: String,
        /// A section row on the chapter page, when the address came from a book-section result.
        anchor: Option<String>,
    },
    /// Spell lists by class and level.
    Spells,
    /// One class's spell list. `class` is the name that the spells carry, such as `Wizard`.
    SpellList {
        class: String,
        /// The level that the address opens the list at. The list holds every level.
        level: Option<u8>,
        /// The filters by [`SPELL_FILTERS`], in the order they were chosen: values of one field
        /// combine with OR. Empty is every spell.
        facets: Vec<(String, String)>,
        /// The text of the name field, as typed. Empty is no name filter.
        name: String,
    },
    /// Feats that other feats require, with their chains. `open` is the chain head that is shown
    /// open and scrolled to, so Back from one of its feats returns to it.
    FeatChains {
        open: Option<EntryId>,
    },
    Entry {
        id: EntryId,
        anchor: Option<String>,
        /// The book the reader came from. It survives reload, so previous/next follows the same
        /// book after the page is opened again.
        book: Option<String>,
        /// The feat whose chain the reader opened this entry from.
        chain: Option<EntryId>,
        /// The part of a class page to open at (`?s=archetypes`). The entry id is the same:
        /// a section is a place on the page, not another entry. Overview has no value.
        section: Option<Section>,
        /// The archetype list's choices (`?keep=` and `?with=`). Empty on every other page.
        arch: ArchFilter,
    },
    /// The Tools page: the tools and the groups of Quick reference. The Tools tab.
    Quick,
    /// Quick reference: a group of rules, and the one that is open.
    QuickReference(QuickPlace),
    Spellcasting,
    AttackRoutine,
    Dice,
    FractionalBonuses,
    Encounter,
    Settings,
    /// The versions, the check for updates and what this device keeps (#1165). It belongs to
    /// Settings in the navigation, as the next page does.
    About,
    /// Timings and storage that this device recorded, for a bug report (#423).
    Diagnostics,
    Legal,
    /// Holds the hash that did not match any route.
    NotFound(String),
}

impl Route {
    /// A search route with only query text.
    pub fn search(q: impl Into<String>) -> Self {
        Route::Search {
            q: q.into(),
            kinds: Vec::new(),
            sources: Vec::new(),
            facets: Vec::new(),
            linked: None,
            sections: false,
        }
    }

    /// The entries of `kind` at one end of the references of `id`.
    pub fn linked(id: &EntryId, way: Way, kind: EntryKind, q: impl Into<String>) -> Self {
        Route::Search {
            q: q.into(),
            kinds: vec![kind],
            sources: Vec::new(),
            facets: Vec::new(),
            linked: Some(Linked {
                way,
                id: id.to_string(),
            }),
            sections: false,
        }
    }

    /// Books with no search.
    pub fn books() -> Self {
        Route::Books {
            find: String::new(),
        }
    }

    /// Manage books with no search.
    pub fn books_manage() -> Self {
        Route::BooksManage {
            group: None,
            find: String::new(),
        }
    }

    /// A class's spell list, from its start or at one level, with every spell.
    pub fn spell_list(class: impl Into<String>, level: Option<u8>) -> Self {
        Route::SpellList {
            class: class.into(),
            level,
            facets: Vec::new(),
            name: String::new(),
        }
    }

    /// The feat chains page with no chain asked open.
    pub fn feat_chains() -> Self {
        Route::FeatChains { open: None }
    }

    pub fn entry(id: EntryId) -> Self {
        Route::Entry {
            id,
            anchor: None,
            book: None,
            chain: None,
            section: None,
            arch: Default::default(),
        }
    }

    pub fn entry_from_chain(id: EntryId, head: EntryId) -> Self {
        Route::Entry {
            id,
            anchor: None,
            book: None,
            chain: Some(head),
            section: None,
            arch: Default::default(),
        }
    }

    pub fn chain(&self) -> Option<EntryId> {
        match self {
            Route::Entry { chain, .. } => chain.clone(),
            _ => None,
        }
    }

    /// An entry at a place in it.
    pub fn entry_at(id: EntryId, anchor: Option<String>) -> Self {
        Route::Entry {
            id,
            anchor,
            book: None,
            chain: None,
            section: None,
            arch: Default::default(),
        }
    }

    /// An entry opened from a book or a chapter page, carrying the book into the URL.
    pub fn entry_in_book(id: EntryId, source: impl Into<String>) -> Self {
        Route::Entry {
            id,
            anchor: None,
            book: Some(source.into()),
            chain: None,
            section: None,
            arch: Default::default(),
        }
    }

    /// A kind's A to Z list, opening its first letter group.
    pub fn browse_kind(kind: EntryKind) -> Self {
        Route::BrowseKind {
            kind,
            group: None,
            facets: Vec::new(),
            source: None,
            name: String::new(),
            sort: ListSort::Name,
            stat_blocks: false,
            adds: false,
        }
    }

    /// A kind's A to Z list with one letter group open.
    #[cfg(test)]
    pub fn browse_kind_letter(kind: EntryKind, letter: char) -> Self {
        Route::BrowseKind {
            kind,
            group: Some(GroupKey::Letter(letter)),
            facets: Vec::new(),
            source: None,
            name: String::new(),
            sort: ListSort::Name,
            stat_blocks: false,
            adds: false,
        }
    }

    /// A kind's A to Z list narrowed by `facets`, opening its first letter group.
    pub fn browse_kind_facets(kind: EntryKind, facets: Vec<(String, String)>) -> Self {
        Route::BrowseKind {
            kind,
            group: None,
            facets,
            source: None,
            name: String::new(),
            sort: ListSort::Name,
            stat_blocks: false,
            adds: false,
        }
    }

    /// The same list with a letter group open, keeping the rest.
    #[cfg(test)]
    pub fn with_letter(&self, letter: char) -> Self {
        self.with_group(Some(GroupKey::Letter(letter)))
    }

    /// The same list with a group open, or with its first one for `None`, keeping the rest.
    pub fn with_group(&self, key: Option<GroupKey>) -> Self {
        let mut next = self.clone();
        if let Route::BrowseKind { group, .. } = &mut next {
            *group = key;
        }
        next
    }

    /// The same list in another order, at its first group: a letter is no place among ratings.
    pub fn with_sort(mut self, order: ListSort) -> Self {
        if let Route::BrowseKind { sort, group, .. } = &mut self
            && *sort != order
        {
            *sort = order;
            *group = None;
        }
        self
    }

    /// The same list limited to `source`, keeping the rest. `None` removes the book filter, which
    /// is what the pill on the list does.
    pub fn with_source(&self, book: Option<String>) -> Self {
        let mut next = self.clone();
        if let Route::BrowseKind { source, .. } = &mut next {
            *source = book;
        }
        next
    }

    /// The same list with a name filter, keeping the letter group, the facets and the source.
    pub fn with_name(mut self, text: String) -> Self {
        if let Route::BrowseKind { name, .. } = &mut self {
            *name = text;
        }
        self
    }

    /// A list of rules with nothing chosen.
    pub fn rule_list(list: RuleListPage) -> Self {
        Self::RuleList {
            list,
            facets: Vec::new(),
            name: String::new(),
        }
    }

    /// The creature list that adds to the encounter.
    pub fn encounter_creatures(facets: Vec<(String, String)>) -> Self {
        Route::browse_kind_facets(EntryKind::Creature, facets).with_adds(true)
    }

    /// The same list as one to browse, or as the one that adds to the encounter.
    pub fn with_adds(mut self, on: bool) -> Self {
        if let Route::BrowseKind { adds, .. } = &mut self {
            *adds = on;
        }
        self
    }

    pub fn with_stat_blocks(mut self, on: bool) -> Self {
        if let Route::BrowseKind {
            kind: EntryKind::Creature,
            stat_blocks,
            ..
        } = &mut self
        {
            *stat_blocks = on;
        }
        self
    }

    /// The list of a kind with the choices that a query says.
    fn parse_kind(kind: EntryKind, query: Option<&str>) -> Self {
        let sort = ListSort::parse(&parse_text(query, "sort"));
        Route::BrowseKind {
            kind,
            group: GroupKey::parse(sort, &parse_text(query, "l")),
            facets: parse_facets(query),
            source: parse_source(query),
            name: parse_text(query, "name"),
            sort,
            stat_blocks: kind == EntryKind::Creature && parse_text(query, "scope") == "stat",
            adds: false,
        }
    }

    /// Parses `location.hash`, with or without the leading `#`.
    pub fn parse(hash: &str) -> Route {
        let raw = hash.strip_prefix('#').unwrap_or(hash);
        let not_found = || Route::NotFound(hash.to_string());
        if raw.is_empty() || raw == "/" {
            return Route::Home;
        }
        let Some(rest) = raw.strip_prefix('/') else {
            return not_found();
        };
        let (path, query) = match rest.split_once('?') {
            Some((path, query)) => (path, Some(query)),
            None => (rest, None),
        };
        let path = path.trim_end_matches('/');
        let segments: Vec<&str> = path.split('/').collect();
        match segments.as_slice() {
            [""] => Route::Home,
            ["search"] => parse_search(query),
            ["browse"] => Route::Home,
            ["browse", "kind", slug] => percent_decode(slug)
                .and_then(|slug| EntryKind::from_slug(&slug))
                .map_or_else(not_found, |kind| {
                    if kind == EntryKind::Rule {
                        Route::books()
                    } else {
                        Route::parse_kind(kind, query)
                    }
                }),
            ["browse", "source", id] => match percent_decode(id) {
                Some(id) if retirement(&id) == Some(Retirement::Books) => Route::BookRemoved(id),
                Some(id) if !id.is_empty() => {
                    Route::BrowseSource(aliased_book_source(&id).to_string())
                }
                _ => not_found(),
            },
            // `active` is the old address of the page; both parse to the same route. A `set`
            // query is a shared book set (#408): the canonical address is under `manage`, and
            // `#/books?set=` (where the link pointed first) means the same.
            ["books", "manage"] | ["books", "active"] => match shared_set(query) {
                Some(code) if segments == ["books", "manage"] => Route::BooksSet(code),
                _ => Route::BooksManage {
                    group: None,
                    find: parse_text(query, "q"),
                },
            },
            // An unknown group opens the groups.
            ["books", "manage", group] => Route::BooksManage {
                group: Tier::from_slug(group),
                find: parse_text(query, "q"),
            },
            // There is one order. A link from when Books had sort options opens the list.
            ["books"] | ["browse", "books"] => match shared_set(query) {
                Some(code) if segments == ["books"] => Route::BooksSet(code),
                _ => Route::Books {
                    find: parse_text(query, "q"),
                },
            },
            ["browse", "book", id] => match percent_decode(id) {
                Some(source) if retirement(&source).is_some() => retired_book_route(&source),
                Some(source) if !source.is_empty() => {
                    let source = aliased_book_source(&source).to_string();
                    let chapter = query.and_then(parse_contents_row);
                    match EntryKind::from_slug(&parse_text(query, "kind")) {
                        Some(kind) if chapter.is_none() => Route::BookKind {
                            source,
                            kind,
                            name: parse_text(query, "name"),
                            sort: ListSort::parse(&parse_text(query, "sort")),
                        },
                        _ => Route::Book { source, chapter },
                    }
                }
                _ => not_found(),
            },
            // A chapter page. The id is one path segment, so it is percent-encoded as a whole;
            // the issue's `#/books/<source>/<chapter>` shape opens the same page.
            ["browse", "book", source, chapter] | ["books", source, chapter] => {
                match (percent_decode(source), percent_decode(chapter)) {
                    (Some(source), Some(_)) if retirement(&source).is_some() => {
                        retired_book_route(&source)
                    }
                    (Some(source), Some(chapter)) if !source.is_empty() && !chapter.is_empty() => {
                        Route::BookChapter {
                            source: aliased_book_source(&source).to_string(),
                            chapter,
                            anchor: query
                                .and_then(|q| query_pairs(q).find(|(k, _)| k == "a"))
                                .map(|(_, v)| v)
                                .filter(|v| !v.is_empty()),
                        }
                    }
                    _ => not_found(),
                }
            }
            ["spells"] => Route::Spells,
            ["spells", class] => match percent_decode(class) {
                Some(class) if !class.is_empty() => Route::SpellList {
                    class,
                    level: None,
                    facets: parse_spell_filters(query),
                    name: parse_text(query, "name"),
                },
                _ => not_found(),
            },
            ["spells", class, level] => {
                let level = (!level.is_empty() && level.bytes().all(|b| b.is_ascii_digit()))
                    .then(|| level.parse::<u8>().ok())
                    .flatten();
                match (percent_decode(class), level) {
                    (Some(class), Some(level)) if !class.is_empty() => Route::SpellList {
                        class,
                        level: Some(level),
                        facets: parse_spell_filters(query),
                        name: parse_text(query, "name"),
                    },
                    _ => not_found(),
                }
            }
            ["forms", slug] => {
                crate::forms::Spell::parse(slug).map_or_else(not_found, |spell| Route::Forms {
                    spell,
                    facets: parse_facets(query),
                    name: parse_text(query, "name"),
                })
            }
            ["forms", slug, id @ ..] => match (
                crate::forms::Spell::parse(slug),
                EntryId::parse(id.join("/")),
            ) {
                (Some(spell), Ok(id)) => Route::Form { spell, id },
                _ => not_found(),
            },
            ["lists", slug] => RuleListPage::ALL
                .into_iter()
                .find(|list| list.slug() == *slug)
                .map_or_else(not_found, |list| Route::RuleList {
                    list,
                    facets: parse_facets(query),
                    name: parse_text(query, "name"),
                }),
            ["feats", "chains"] => Route::FeatChains {
                open: Some(parse_text(query, "open"))
                    .filter(|id| !id.is_empty())
                    .and_then(|id| EntryId::parse(id).ok()),
            },
            ["entry", id @ ..] if !id.is_empty() => {
                let Some(id) = percent_decode(&id.join("/")).and_then(|s| EntryId::parse(s).ok())
                else {
                    return not_found();
                };
                let anchor = query
                    .and_then(|q| query_pairs(q).find(|(k, _)| k == "a"))
                    .map(|(_, v)| v)
                    .filter(|v| !v.is_empty());
                let book = query
                    .and_then(|q| query_pairs(q).find(|(k, _)| k == "book"))
                    .map(|(_, v)| aliased_book_source(&v).to_string())
                    .filter(|v| !v.is_empty());
                let section = query
                    .and_then(|q| query_pairs(q).find(|(k, _)| k == "s"))
                    .and_then(|(_, v)| Section::from_slug(&v));
                let mut keep: Vec<String> = Vec::new();
                for (_, value) in query
                    .into_iter()
                    .flat_map(query_pairs)
                    .filter(|(k, _)| k == "keep")
                {
                    if !value.is_empty() && !keep.contains(&value) {
                        keep.push(value);
                    }
                }
                let with = query
                    .and_then(|q| query_pairs(q).find(|(k, _)| k == "with"))
                    .and_then(|(_, v)| EntryId::parse(v).ok());
                let text = |name: &str| {
                    query
                        .and_then(|q| query_pairs(q).find(|(k, _)| k == name))
                        .map(|(_, v)| v)
                        .filter(|v| !v.is_empty())
                };
                let chain = text("chain")
                    .filter(|_| book.is_none())
                    .and_then(|id| EntryId::parse(id).ok());
                let options = OptionChoice {
                    group: text("group"),
                    find: text("find").unwrap_or_default(),
                    source: text("source").map(|v| aliased_book_source(&v).to_string()),
                    level: text("level").and_then(|v| v.parse().ok()),
                };
                let mut picks: Vec<String> = Vec::new();
                for (_, value) in query
                    .into_iter()
                    .flat_map(query_pairs)
                    .filter(|(k, _)| k == "pick")
                {
                    if !value.is_empty() && !picks.contains(&value) && picks.len() < MAX_IN_LINK {
                        picks.push(value);
                    }
                }
                let cart = CartChoice {
                    fits: text("fits").as_deref() == Some("1"),
                    replaces: text("replaces"),
                    picks,
                };
                Route::Entry {
                    id,
                    anchor,
                    book,
                    chain,
                    section,
                    arch: ArchFilter {
                        keep,
                        with,
                        options: Box::new(options),
                        cart: Box::new(cart),
                    },
                }
            }
            // Legacy saved-entry URLs now land on Home, where all stars are listed.
            ["bookmarks"] | ["collection", _] => Route::Home,
            ["quick"] => Route::Quick,
            ["quick", "reference", place @ ..] => {
                QuickPlace::parse(place, query).map_or_else(not_found, Route::QuickReference)
            }
            ["quick", "spellcasting"] => Route::Spellcasting,
            ["quick", "attack-routine"] => Route::AttackRoutine,
            ["quick", "dice"] => Route::Dice,
            ["quick", "fractional-bonuses"] => Route::FractionalBonuses,
            ["quick", "encounter"] => Route::Encounter,
            ["quick", "encounter", "creatures"] => Route::parse_kind(EntryKind::Creature, query)
                .with_source(None)
                .with_adds(true),
            ["settings"] => Route::Settings,
            ["settings", "about"] => Route::About,
            ["settings", "diagnostics"] => Route::Diagnostics,
            ["legal"] => Route::Legal,
            _ => not_found(),
        }
    }

    /// The hash for an anchor `href`, starting with `#/`.
    pub fn href(&self) -> String {
        match self {
            Route::Home => "#/".into(),
            Route::Search {
                q,
                kinds,
                sources,
                facets,
                linked,
                sections,
            } => {
                let mut pairs: Vec<String> = Vec::new();
                if !q.is_empty() {
                    pairs.push(format!("q={}", percent_encode(q)));
                }
                for kind in kinds {
                    pairs.push(format!("kind={}", kind.slug()));
                }
                for source in sources {
                    pairs.push(format!("source={}", percent_encode(source)));
                }
                pairs.extend(facets.iter().map(facet_pair));
                if let Some(Linked { way, id }) = linked {
                    // An id is a path, and a query may hold a slash as it is (RFC 3986).
                    let id = percent_encode(id).replace("%2F", "/");
                    pairs.push(format!("{}={id}", way.key()));
                }
                if *sections {
                    pairs.push("sections=1".into());
                }
                if pairs.is_empty() {
                    "#/search".into()
                } else {
                    format!("#/search?{}", pairs.join("&"))
                }
            }
            Route::BrowseKind {
                kind,
                group,
                facets,
                source,
                name,
                sort,
                stat_blocks,
                adds,
            } => {
                let mut pairs: Vec<String> = Vec::new();
                if let Some(source) = source {
                    pairs.push(format!("source={}", percent_encode(source)));
                }
                pairs.extend(facets.iter().map(facet_pair));
                if *stat_blocks {
                    pairs.push("scope=stat".into());
                }
                if !name.trim().is_empty() {
                    pairs.push(format!("name={}", percent_encode(name)));
                }
                if let Some(sort) = sort.slug() {
                    pairs.push(format!("sort={sort}"));
                }
                if let Some(group) = group {
                    pairs.push(format!("l={}", percent_encode(&group.slug())));
                }
                let page = if *adds {
                    "#/quick/encounter/creatures".to_string()
                } else {
                    format!("#/browse/kind/{}", kind.slug())
                };
                if pairs.is_empty() {
                    page
                } else {
                    format!("{page}?{}", pairs.join("&"))
                }
            }
            Route::BrowseSource(id) => format!("#/browse/source/{}", percent_encode(id)),
            Route::Books { find } => with_text("#/books", "q", find),
            Route::BooksManage { group: None, find } => with_text("#/books/manage", "q", find),
            Route::BooksManage {
                group: Some(group),
                find,
            } => with_text(&format!("#/books/manage/{}", group.slug()), "q", find),
            Route::BooksSet(code) => format!("#/books/manage?set={}", percent_encode(code)),
            Route::BookRemoved(source) => format!("#/browse/book/{}", percent_encode(source)),
            Route::Book { source, chapter } => {
                let base = format!("#/browse/book/{}", percent_encode(source));
                match chapter {
                    Some(ContentsRow::Position(path)) if !path.is_empty() => {
                        format!("{base}?c={}", format_chapter_path(path))
                    }
                    Some(ContentsRow::Stable {
                        chapter,
                        anchor: None,
                    }) => format!("{base}?c=~{}", percent_encode(chapter)),
                    Some(ContentsRow::Stable {
                        chapter,
                        anchor: Some(anchor),
                    }) => format!(
                        "{base}?c=~{}&a={}",
                        percent_encode(chapter),
                        percent_encode(anchor)
                    ),
                    _ => base,
                }
            }
            Route::BookKind {
                source,
                kind,
                name,
                sort,
            } => {
                let mut href = format!(
                    "#/browse/book/{}?kind={}",
                    percent_encode(source),
                    kind.slug()
                );
                if !name.trim().is_empty() {
                    href.push_str(&format!("&name={}", percent_encode(name)));
                }
                if let Some(sort) = sort.slug() {
                    href.push_str(&format!("&sort={sort}"));
                }
                href
            }
            Route::BookChapter {
                source,
                chapter,
                anchor,
            } => match anchor {
                Some(anchor) => format!(
                    "#/browse/book/{}/{}?a={}",
                    percent_encode(source),
                    percent_encode(chapter),
                    percent_encode(anchor)
                ),
                None => format!(
                    "#/browse/book/{}/{}",
                    percent_encode(source),
                    percent_encode(chapter)
                ),
            },
            Route::Spells => "#/spells".into(),
            Route::SpellList {
                class,
                level,
                facets,
                name,
            } => {
                let mut href = match level {
                    Some(level) => format!("#/spells/{}/{level}", percent_encode(class)),
                    None => format!("#/spells/{}", percent_encode(class)),
                };
                for (i, (field, value)) in facets.iter().enumerate() {
                    href.push(if i == 0 { '?' } else { '&' });
                    href.push_str(&format!("{field}={}", percent_encode(value)));
                }
                if !name.trim().is_empty() {
                    href.push(if facets.is_empty() { '?' } else { '&' });
                    href.push_str(&format!("name={}", percent_encode(name)));
                }
                href
            }
            Route::Form { spell, id } => format!("#/forms/{}/{}", spell.slug(), id),
            Route::Forms {
                spell,
                facets,
                name,
            } => filtered_list(format!("#/forms/{}", spell.slug()), facets, name),
            Route::RuleList { list, facets, name } => {
                filtered_list(format!("#/lists/{}", list.slug()), facets, name)
            }
            Route::FeatChains { open: None } => "#/feats/chains".into(),
            Route::FeatChains { open: Some(id) } => {
                with_text("#/feats/chains", "open", id.as_str())
            }
            Route::Entry {
                id,
                anchor,
                book,
                chain,
                section,
                arch,
            } => {
                let mut pairs: Vec<String> = Vec::new();
                if let Some(anchor) = anchor {
                    pairs.push(format!("a={}", percent_encode(anchor)));
                }
                if let Some(book) = book {
                    pairs.push(format!("book={}", percent_encode(book)));
                }
                if let Some(chain) = chain {
                    pairs.push(format!("chain={}", percent_encode(chain.as_str())));
                }
                if let Some(section) = section {
                    pairs.push(format!("s={}", section.slug()));
                }
                for anchor in &arch.keep {
                    pairs.push(format!("keep={}", percent_encode(anchor)));
                }
                if let Some(with) = &arch.with {
                    pairs.push(format!("with={}", percent_encode(with.as_str())));
                }
                let options = &arch.options;
                if let Some(group) = &options.group {
                    pairs.push(format!("group={}", percent_encode(group)));
                }
                if !options.find.trim().is_empty() {
                    pairs.push(format!("find={}", percent_encode(&options.find)));
                }
                if let Some(source) = &options.source {
                    pairs.push(format!("source={}", percent_encode(source)));
                }
                if let Some(level) = options.level {
                    pairs.push(format!("level={level}"));
                }
                if arch.cart.fits {
                    pairs.push("fits=1".into());
                }
                if let Some(replaces) = &arch.cart.replaces {
                    pairs.push(format!("replaces={}", percent_encode(replaces)));
                }
                for pick in &arch.cart.picks {
                    pairs.push(format!("pick={}", percent_encode(pick)));
                }
                if pairs.is_empty() {
                    format!("#/entry/{id}")
                } else {
                    format!("#/entry/{id}?{}", pairs.join("&"))
                }
            }
            Route::Quick => "#/quick".into(),
            Route::QuickReference(place) => format!("#/quick/reference{}", place.path()),
            Route::Spellcasting => "#/quick/spellcasting".into(),
            Route::AttackRoutine => "#/quick/attack-routine".into(),
            Route::Dice => "#/quick/dice".into(),
            Route::FractionalBonuses => "#/quick/fractional-bonuses".into(),
            Route::Encounter => "#/quick/encounter".into(),
            Route::Settings => "#/settings".into(),
            Route::About => "#/settings/about".into(),
            Route::Diagnostics => "#/settings/diagnostics".into(),
            Route::Legal => "#/legal".into(),
            Route::NotFound(hash) if hash.starts_with("#/") => hash.clone(),
            Route::NotFound(_) => "#/".into(),
        }
    }

    /// The archetype list's choices of this route; empty for every other route.
    pub fn arch(&self) -> ArchFilter {
        match self {
            Route::Entry { arch, .. } => arch.clone(),
            _ => ArchFilter::default(),
        }
    }

    /// Whether `other` is a choice of the archetype list on the entry page that `self` shows: the
    /// same entry and book, other choices, no heading anchor, and the section the page is at or
    /// the Archetypes stop that the list's own links name. The page reads the choices from the route
    /// and is not rebuilt, so the frame leaves scroll and focus alone (the reader is looking at the
    /// list). The first choice from a bare address or from an `?a=` address is one too: the list's
    /// links add the stop and drop the anchor, and that must not read as a jump to the section.
    /// Back from that first choice to the bare address is one as well.
    pub fn only_arch_differs(&self, other: &Route) -> bool {
        match (self, other) {
            (
                Route::Entry {
                    id,
                    book,
                    chain,
                    section,
                    arch,
                    ..
                },
                Route::Entry {
                    id: other_id,
                    anchor: None,
                    book: other_book,
                    chain: other_chain,
                    section: other_section,
                    arch: other_arch,
                },
            ) => {
                id == other_id
                    && book == other_book
                    && chain == other_chain
                    && arch != other_arch
                    && (section == other_section
                        || *other_section == Some(Section::Archetypes)
                        || (*section == Some(Section::Archetypes) && other_section.is_none()))
            }
            _ => false,
        }
    }

    /// Whether `other` is a choice of the Options section on the entry page that `self` shows: the
    /// same entry and book, no heading anchor, the Options stop, and other options choices (a
    /// group chip, a filter or a typed name). The reader is looking at the list, so the frame
    /// leaves scroll and focus alone, also for the first choice from an address that names no
    /// stop (the reader scrolled to the chips by hand). A link that opens the section scrolls to
    /// it itself, and a row of the index keeps the choices, so it is a section jump. Back from
    /// the section is no such choice and returns to where the reader was (#739).
    pub fn only_options_differ(&self, other: &Route) -> bool {
        match (self, other) {
            (
                Route::Entry {
                    id,
                    book,
                    chain,
                    arch,
                    ..
                },
                Route::Entry {
                    id: other_id,
                    anchor: None,
                    book: other_book,
                    chain: other_chain,
                    section: Some(Section::Options),
                    arch: other_arch,
                },
            ) => {
                id == other_id
                    && book == other_book && chain == other_chain
                    && arch.options != other_arch.options
                    // A change of the archetype list's choices on the way is not a choice here.
                    && arch.keep == other_arch.keep
                    && arch.with == other_arch.with
            }
            _ => false,
        }
    }

    /// Whether `other` is another choice in the cart on the page that `self` shows
    /// (#1104), at the same place of it. The reader looks at the list, so the frame leaves scroll and
    /// focus alone.
    pub fn only_cart_differs(&self, other: &Route) -> bool {
        let (Route::Entry { arch, .. }, Route::Entry { arch: next, .. }) = (self, other) else {
            return false;
        };
        let cart = &next.cart;
        arch.cart != *cart && {
            let mut same = self.clone();
            if let Route::Entry { arch, .. } = &mut same {
                arch.cart = cart.clone();
            }
            same == *other
        }
    }

    /// The section of a class page that this route opens at.
    pub fn section(&self) -> Option<Section> {
        match self {
            Route::Entry { section, .. } => *section,
            _ => None,
        }
    }

    /// Whether moving from `self` to `other` is a jump inside the entry page that is on screen:
    /// the same entry and book, `other` names no heading anchor, and the address differs, which
    /// is another section or an `?a=` that the jump clears. The page stays, so the move scrolls it
    /// and does not rebuild it, and focus stays where the reader put it or moves to the section's
    /// heading. For a move to an `?a=` address see [`Self::anchor_jump`].
    pub fn is_section_jump(&self, other: &Route) -> bool {
        match (self, other) {
            (
                Route::Entry {
                    id, book, chain, ..
                },
                Route::Entry {
                    id: other_id,
                    anchor: None,
                    book: other_book,
                    chain: other_chain,
                    ..
                },
            ) => id == other_id && book == other_book && chain == other_chain && self != other,
            // Another place of the chapter that is on screen.
            (Route::BookChapter { .. }, Route::BookChapter { anchor: None, .. }) => {
                self.same_chapter(other) && self != other
            }
            _ => false,
        }
    }

    /// The heading that `other` names on the entry page that `self` shows: the same entry and book,
    /// and another address. When the page stays, the move is a jump inside it, as
    /// [`Self::is_section_jump`] is. The caller knows whether the heading is on the page.
    pub fn anchor_jump<'a>(&self, other: &'a Route) -> Option<&'a str> {
        match (self, other) {
            (
                Route::Entry {
                    id, book, chain, ..
                },
                Route::Entry {
                    id: other_id,
                    anchor: Some(anchor),
                    book: other_book,
                    chain: other_chain,
                    ..
                },
            ) if id == other_id && book == other_book && chain == other_chain && self != other => {
                Some(anchor)
            }
            (
                Route::BookChapter { .. },
                Route::BookChapter {
                    anchor: Some(anchor),
                    ..
                },
            ) if self.same_chapter(other) && self != other => Some(anchor),
            _ => None,
        }
    }

    /// Whether both routes are the page of one chapter, whatever place of it they name.
    pub fn same_chapter(&self, other: &Route) -> bool {
        matches!((self, other), (
            Route::BookChapter { source: a, chapter: b, .. },
            Route::BookChapter { source: c, chapter: d, .. },
        ) if a == c && b == d)
    }

    /// The anchor to scroll to after the route renders.
    pub fn anchor(&self) -> Option<std::borrow::Cow<'_, str>> {
        match self {
            Route::Entry { anchor, .. } | Route::BookChapter { anchor, .. } => {
                anchor.as_deref().map(std::borrow::Cow::Borrowed)
            }
            // The levels of a spell list stand below each other on one page.
            Route::SpellList { level, .. } => {
                level.map(|level| std::borrow::Cow::Owned(level_anchor(level)))
            }
            _ => None,
        }
    }
}

/// What a change of the address is to the page on screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Move {
    /// The page wrote its own address, such as a typed name, a filter or an open group. The scroll
    /// and the focus stay with the reader.
    Same,
    /// A jump to a place of the page: the page scrolls, and the focus goes to that place.
    Section,
    /// Another part or order of the book on screen: the list starts at its top, and the focus stays
    /// on the control.
    Part,
    /// A page that the reader has just come to.
    New,
}

/// What only the browser knows about a change of the address.
#[derive(Clone, Copy)]
pub struct Screen {
    /// The history entry is still the one whose arrival is on screen ([`is_current_arrival`]). A page
    /// that edits its entry stays; the same address on another entry is a new visit.
    pub current: bool,
    /// The screen is wide enough for a list beside its groups.
    pub wide: bool,
    /// The library has pages of its books, so an old publication address is one of them.
    pub book_pages: bool,
    /// A link on the page asked for the jump and wants the focus at its end.
    pub asked: bool,
    /// The page has an index that names this place.
    pub indexed: fn(&str) -> bool,
    /// The page has this place.
    pub holds: fn(&str) -> bool,
}

/// Compares two addresses: whether `next` is the page that `shown` is, and what the frame does. This
/// is the one place that knows which pages write their own address. The routes that give
/// [`Move::Same`] have equal [`page_key`]s, and a test holds the two together.
pub fn page_move(shown: &Route, next: &Route, screen: Screen) -> Move {
    use Route as R;
    let one_book = matches!(
        (shown, next),
        (
            R::Book { source: a, .. } | R::BookKind { source: a, .. },
            R::Book { source: b, .. } | R::BookKind { source: b, .. },
        ) if a == b
    );
    let same = if shown == next {
        screen.current
    } else {
        match (shown, next) {
            (R::Search { .. }, R::Search { .. }) => true,
            // The find text and a disclosure edit the entry. A strip or a link makes another one.
            _ if one_book => screen.current,
            (R::FeatChains { .. }, R::FeatChains { .. })
            | (R::QuickReference(_), R::QuickReference(_)) => screen.current,
            (
                R::SpellList {
                    class: a, level: x, ..
                },
                R::SpellList {
                    class: b, level: y, ..
                },
            ) => a == b && x == y,
            (R::Forms { spell: a, .. }, R::Forms { spell: b, .. }) => a == b,
            (R::RuleList { list: a, .. }, R::RuleList { list: b, .. }) => a == b,
            // Another letter or rating is a jump down the list, which starts at its top.
            (
                R::BrowseKind {
                    facets,
                    name,
                    sort,
                    stat_blocks,
                    ..
                },
                R::BrowseKind {
                    facets: f,
                    name: n,
                    sort: s,
                    stat_blocks: b,
                    ..
                },
            ) => {
                own_address(shown) == own_address(next)
                    && (facets != f || name != n || sort != s || stat_blocks != b)
            }
            (R::Books { .. } | R::BookRemoved(_), R::Books { .. }) => true,
            // On a wide screen another group opens beside the groups.
            (R::BooksManage { group: a, .. }, R::BooksManage { group: b, .. }) => {
                a == b || screen.wide
            }
            // Typing beside the question of a share link keeps the page. The answer is no typing.
            (R::BooksSet(_), R::BooksManage { find, .. }) => !find.is_empty(),
            (R::Entry { .. }, R::Entry { .. }) => {
                shown.only_arch_differs(next)
                    || shown.only_options_differ(next)
                    || shown.only_cart_differs(next)
            }
            _ => false,
        }
    };
    let jumps = || {
        shown.is_section_jump(next)
            // The levels of a spell list stand below each other on one page.
            || matches!(
                (shown, next),
                (
                    R::SpellList { class: a, level: x, .. },
                    R::SpellList { class: b, level: y, .. },
                ) if a == b && x != y
            )
            || shown.anchor_jump(next).is_some_and(|anchor| {
                screen.asked
                    || (screen.indexed)(anchor)
                    || (shown.same_chapter(next) && (screen.holds)(anchor))
            })
    };
    if same {
        Move::Same
    } else if one_book {
        Move::Part
    } else if jumps() {
        Move::Section
    } else {
        Move::New
    }
}

/// The key of the page that `next` builds, given the key of the page on screen. A page with an equal
/// key stays built and reads the rest of its address from the route: a page that is built again while
/// the reader types would lose the focus in its field, its open menu and its open disclosures.
pub fn page_key(shown: Option<&Route>, next: &Route, screen: Screen) -> Route {
    // A move to a place that the page on screen has does not build it again.
    let stays = |anchor: &Option<String>, has: fn(&str) -> bool| anchor.as_deref().is_none_or(has);
    match (shown, next) {
        (
            Some(Route::Entry {
                id,
                anchor,
                book,
                chain,
                ..
            }),
            Route::Entry {
                id: next_id,
                anchor: next_anchor,
                book: next_book,
                chain: next_chain,
                ..
            },
        ) if id == next_id
            && book == next_book
            && chain == next_chain
            && stays(next_anchor, screen.indexed) =>
        {
            Route::Entry {
                id: id.clone(),
                anchor: anchor.clone(),
                book: book.clone(),
                chain: chain.clone(),
                section: None,
                arch: ArchFilter::default(),
            }
        }
        (Some(shown), Route::BookChapter { anchor, .. })
            if shown.same_chapter(next) && stays(anchor, screen.holds) =>
        {
            shown.clone()
        }
        // An old link to a publication is its book page when the library has book order.
        (_, Route::BrowseSource(source)) if screen.book_pages => Route::Book {
            source: source.clone(),
            chapter: None,
        },
        _ => own_address(next),
    }
}

/// A route without what the page itself writes into its address.
fn own_address(route: &Route) -> Route {
    match route.clone() {
        Route::Search { .. } => Route::search(""),
        Route::Book { source, .. } | Route::BookKind { source, .. } => Route::Book {
            source,
            chapter: None,
        },
        // A share link is Manage books with a question on top. The answer takes the code out of the
        // address and must keep the page, which has the line with Undo.
        Route::BooksSet(_) | Route::BooksManage { .. } => Route::books_manage(),
        Route::Books { .. } | Route::BookRemoved(_) => Route::books(),
        Route::SpellList { class, .. } => Route::spell_list(class, None),
        Route::BrowseKind {
            kind, source, adds, ..
        } => Route::browse_kind(kind).with_source(source).with_adds(adds),
        Route::Forms { spell, .. } => spell.list(),
        Route::RuleList { list, .. } => Route::rule_list(list),
        Route::FeatChains { .. } => Route::feat_chains(),
        Route::QuickReference(_) => Route::QuickReference(QuickPlace::default()),
        // The section of a class page is a place on it, and so are the choices of its lists.
        Route::Entry {
            id,
            anchor,
            book,
            chain,
            ..
        } => Route::Entry {
            id,
            anchor,
            book,
            chain,
            section: None,
            arch: ArchFilter::default(),
        },
        other => other,
    }
}

impl Route {
    /// Whether the page stays built when the choice of active books changes. These pages write that
    /// choice themselves, or show the answer to it, and a rebuild after each toggle would drop the
    /// focus and the open disclosures.
    pub fn outlives_book_choice(&self) -> bool {
        matches!(
            self,
            Route::Books { .. }
                | Route::BooksSet(_)
                | Route::BookRemoved(_)
                | Route::BooksManage { .. }
                | Route::Book { .. }
                | Route::BookChapter { .. }
                | Route::Settings
        )
    }

    /// Whether each visit builds the page anew, also from the same page (#846).
    pub fn is_new_each_visit(&self) -> bool {
        matches!(self, Route::FeatChains { .. })
    }

    /// Whether the page puts the focus in a field of its own.
    pub fn takes_focus(&self) -> bool {
        matches!(self, Route::Search { .. })
    }
}

/// The Contents row that a book address marks. A `c` that starts with `~` names a chapter page by
/// id and, with `a`, a row on it. Any other `c` is the old position, `3.2`. A chapter id that is
/// digits and dots is still unambiguous, because the id always follows the `~`.
fn parse_contents_row(query: &str) -> Option<ContentsRow> {
    let (_, value) = query_pairs(query).find(|(k, _)| k == "c")?;
    let Some(chapter) = value.strip_prefix('~') else {
        return parse_chapter_path(&value).map(ContentsRow::Position);
    };
    if chapter.is_empty() {
        return None;
    }
    let anchor = query_pairs(query)
        .find(|(k, _)| k == "a")
        .map(|(_, v)| v)
        .filter(|v| !v.is_empty());
    Some(ContentsRow::Stable {
        chapter: chapter.to_string(),
        anchor,
    })
}

/// `3.2` for the 0-based path `[2, 1]`: the URL numbers chapters from 1, as a reader counts.
pub fn format_chapter_path(path: &[usize]) -> String {
    path.iter()
        .map(|i| (i + 1).to_string())
        .collect::<Vec<_>>()
        .join(".")
}

/// The inverse of [`format_chapter_path`]. `None` for an empty or malformed path.
pub fn parse_chapter_path(text: &str) -> Option<Vec<usize>> {
    let path: Option<Vec<usize>> = text
        .split('.')
        .map(|part| {
            let ok =
                !part.is_empty() && part.len() <= 5 && part.bytes().all(|b| b.is_ascii_digit());
            ok.then(|| part.parse::<usize>().ok())
                .flatten()
                .and_then(|n| n.checked_sub(1))
        })
        .collect();
    path.filter(|p| !p.is_empty())
}

/// The order of a kind list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ListSort {
    /// A to Z, under letters.
    #[default]
    Name,
    /// By challenge rating, lowest first, under ratings. Entries without one come last.
    RatingUp,
    /// By challenge rating, highest first. Entries without one still come last.
    RatingDown,
    /// By price, cheapest first, under price bands. Entries without one come last.
    PriceUp,
    /// By price, dearest first. Entries without one still come last.
    PriceDown,
    /// In the order of the pages, on the page of a book. Entries without a page come last.
    Page,
}

impl ListSort {
    pub const ALL: [ListSort; 6] = [
        ListSort::Name,
        ListSort::RatingUp,
        ListSort::RatingDown,
        ListSort::PriceUp,
        ListSort::PriceDown,
        ListSort::Page,
    ];

    /// The `sort=` value. The default order has none.
    pub fn slug(self) -> Option<&'static str> {
        match self {
            ListSort::Name => None,
            ListSort::RatingUp => Some("cr"),
            ListSort::RatingDown => Some("cr-desc"),
            ListSort::PriceUp => Some("price"),
            ListSort::PriceDown => Some("price-desc"),
            ListSort::Page => Some("page"),
        }
    }

    /// An unknown order is the default one.
    pub fn parse(value: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|sort| sort.slug() == Some(value))
            .unwrap_or_default()
    }
}

/// One group of a long list, which the jump bar and `?l=` name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GroupKey {
    /// `#` holds the titles that start with no letter.
    Letter(char),
    /// `None` holds the entries without a rating.
    Rating(Option<ChallengeRating>),
    /// A position in [`PRICE_BANDS`]. `None` holds the entries without one price.
    Price(Option<usize>),
}

impl GroupKey {
    /// The `l=` value.
    fn slug(self) -> String {
        match self {
            GroupKey::Letter(letter) => letter.to_string(),
            GroupKey::Rating(Some(rating)) => rating.display(),
            GroupKey::Price(Some(band)) => PRICE_BANDS[band].slug.into(),
            GroupKey::Rating(None) | GroupKey::Price(None) => "none".into(),
        }
    }

    fn parse(sort: ListSort, value: &str) -> Option<Self> {
        match sort {
            ListSort::Name => parse_letter(value).map(GroupKey::Letter),
            ListSort::PriceUp | ListSort::PriceDown if value == "none" => {
                Some(GroupKey::Price(None))
            }
            ListSort::PriceUp | ListSort::PriceDown => {
                price_band_named(value).map(|band| GroupKey::Price(Some(band)))
            }
            _ if value == "none" => Some(GroupKey::Rating(None)),
            _ => ChallengeRating::parse(value).map(|rating| GroupKey::Rating(Some(rating))),
        }
    }

    /// The text of its button in the jump bar.
    pub fn short(self) -> String {
        match self {
            GroupKey::Rating(None) | GroupKey::Price(None) => "None".into(),
            GroupKey::Price(Some(band)) => PRICE_BANDS[band].short.into(),
            key => key.slug(),
        }
    }

    /// The text of its heading.
    pub fn heading(self) -> String {
        match self {
            GroupKey::Rating(Some(rating)) => format!("CR {}", rating.display()),
            GroupKey::Rating(None) => "No CR".into(),
            GroupKey::Price(Some(band)) => PRICE_BANDS[band].label.into(),
            GroupKey::Price(None) => "No single price".into(),
            key => key.slug(),
        }
    }

    /// The id of its section on the page.
    pub fn dom_id(self) -> String {
        match self {
            GroupKey::Letter('#') => "letter-other".into(),
            GroupKey::Letter(letter) => format!("letter-{letter}"),
            GroupKey::Rating(Some(rating)) => format!("rating-{}", rating.twenty_fourths),
            GroupKey::Rating(None) => "rating-none".into(),
            GroupKey::Price(Some(band)) => format!("price-{band}"),
            GroupKey::Price(None) => "price-none".into(),
        }
    }
}

/// A letter group selector: one ASCII letter in either case, or `#` for digits and symbols.
fn parse_letter(value: &str) -> Option<char> {
    let mut chars = value.chars();
    let letter = chars.next()?.to_ascii_uppercase();
    if chars.next().is_some() {
        return None;
    }
    (letter.is_ascii_uppercase() || letter == '#').then_some(letter)
}

pub use cast_iron_schema::books::toc_id;

fn parse_search(query: Option<&str>) -> Route {
    let (mut q, mut kinds, mut sources) = (String::new(), Vec::new(), Vec::new());
    let (mut linked, mut sections) = (None, false);
    for (key, value) in query.into_iter().flat_map(query_pairs) {
        match key.as_str() {
            "q" => q = value,
            "sections" => sections = value == "1",
            "kind" => kinds.extend(EntryKind::from_slug(&value)),
            // A retired book id filters by the book that holds its entries now, so an old link
            // still matches entries by membership.
            "source" => sources.push(aliased_book_source(&value).to_string()),
            // The first pair counts. An empty one stays: it names no entry, and the page says so.
            key => {
                if let (None, Some(way)) = (&linked, Way::ALL.into_iter().find(|w| w.key() == key))
                {
                    let id = value.trim().to_string();
                    linked = Some(Linked { way, id });
                }
            }
        }
    }
    Route::Search {
        q,
        kinds,
        sources,
        facets: parse_facets(query),
        linked,
        sections,
    }
}

fn filtered_list(mut href: String, facets: &[(String, String)], name: &str) -> String {
    let mut pairs: Vec<String> = facets.iter().map(facet_pair).collect();
    if !name.trim().is_empty() {
        pairs.push(format!("name={}", percent_encode(name)));
    }
    if !pairs.is_empty() {
        href.push('?');
        href.push_str(&pairs.join("&"));
    }
    href
}

/// `facet=field:value` as it appears in a URL.
fn facet_pair((field, value): &(String, String)) -> String {
    format!("facet={}:{}", percent_encode(field), percent_encode(value))
}

/// The fields of a spell list's filters, in the order of the address. Each is a key of its own:
/// `?school=evocation&save=will`.
const SPELL_FILTERS: [&str; 5] = ["school", "save", "cast", "book", "spell_level"];

/// The filters of a spell list's query, in order, each value once. A value is a word that the app
/// chose, in lower case.
fn parse_spell_filters(query: Option<&str>) -> Vec<(String, String)> {
    let mut filters: Vec<(String, String)> = Vec::new();
    for (key, value) in query.into_iter().flat_map(query_pairs) {
        let pair = (key, value.trim().to_lowercase());
        let known = SPELL_FILTERS.contains(&pair.0.as_str());
        if known && !pair.1.is_empty() && !filters.contains(&pair) {
            filters.push(pair);
        }
    }
    filters
}

/// The id of the heading of a level on a spell list.
pub fn level_anchor(level: u8) -> String {
    format!("level-{level}")
}

/// The `<key>=<text>` of a query: the first one, empty when it has none or holds only blanks.
/// Spell lists keep their name filter in `name`, and Books and Manage books their find in `q`.
fn parse_text(query: Option<&str>, key: &str) -> String {
    query
        .into_iter()
        .flat_map(query_pairs)
        .find(|(found, _)| found == key)
        .map(|(_, value)| value)
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_default()
}

/// `base` with `?<key>=<text>` after it, or `base` alone when the text is blank.
fn with_text(base: &str, key: &str, text: &str) -> String {
    if text.trim().is_empty() {
        base.to_string()
    } else {
        format!("{base}?{key}={}", percent_encode(text))
    }
}

/// The `source=<id>` of a list page's query, when it has one.
/// The route for an address of a book tree that the corpus deleted. A chapter address uses the
/// book's destination too, because the old chapters did not carry over.
fn retired_book_route(source: &str) -> Route {
    match retirement(source) {
        Some(Retirement::Book(book)) => Route::Book {
            source: book.to_string(),
            chapter: None,
        },
        _ => Route::BookRemoved(source.to_string()),
    }
}

fn parse_source(query: Option<&str>) -> Option<String> {
    query
        .and_then(|q| query_pairs(q).find(|(key, _)| key == "source"))
        .map(|(_, value)| aliased_book_source(&value).to_string())
        .filter(|value| !value.is_empty())
}

/// The `facet=field:value` pairs of a query string, in order. Search and a list page read them
/// the same way.
fn parse_facets(query: Option<&str>) -> Vec<(String, String)> {
    query
        .into_iter()
        .flat_map(|q| q.split('&'))
        .filter_map(|pair| parse_facet(pair.strip_prefix("facet=")?))
        .collect()
}

fn parse_facet(raw: &str) -> Option<(String, String)> {
    // The field and value are encoded separately. Split before decoding.
    let (field, value) = raw.split_once(':')?;
    let field = percent_decode(field)?;
    let value = percent_decode(value)?;
    if value.trim().is_empty() {
        return None;
    }
    let value = match field.as_str() {
        "school" => legacy_school(&value),
        "size" => value.to_lowercase(),
        _ => value,
    };
    Some((field, value))
}

#[derive(Clone, Copy, Default, PartialEq)]
pub(crate) struct ListParameters {
    pub shared: bool,
    pub dropped: bool,
}

/// Only choices discarded by the router need checking here. The loaded list checks
/// retained values against the reader's books. Extra URL parameters aren't filters.
pub(crate) fn list_parameters(route: &Route, hash: &str) -> ListParameters {
    let mut result = ListParameters::default();
    let Some((_, query)) = hash.split_once('?') else {
        return result;
    };
    for pair in query.split('&') {
        let Some((key, raw)) = pair.split_once('=') else {
            continue;
        };
        if key == "shared" {
            result.shared |= raw == "1";
            continue;
        }
        if raw.is_empty() {
            continue;
        }
        result.dropped |= match (route, key) {
            (Route::Search { .. } | Route::BrowseKind { .. }, "facet") => {
                parse_facet(raw).is_none() && !raw.ends_with(':')
            }
            (Route::SpellList { .. }, key) if SPELL_FILTERS.contains(&key) => {
                percent_decode(raw).is_none()
            }
            (Route::Search { .. } | Route::BrowseKind { .. }, "source") => {
                percent_decode(raw).is_none()
            }
            (Route::Search { .. }, "kind") => percent_decode(raw)
                .and_then(|v| EntryKind::from_slug(&v))
                .is_none(),
            (Route::BrowseKind { .. }, "sort") => percent_decode(raw).is_none_or(|v| {
                !v.trim().is_empty() && v != "name" && ListSort::parse(&v) == ListSort::Name
            }),
            (
                Route::BrowseKind {
                    kind: EntryKind::Creature,
                    ..
                },
                "scope",
            ) => percent_decode(raw).is_none_or(|v| !matches!(v.as_str(), "name" | "stat")),
            _ => false,
        };
    }
    result
}

/// A `school` facet value as the index holds it: the school word alone. Links shared before
/// the facet dropped subschools, such as `school:conjuration (calling)`, land on `conjuration`.
fn legacy_school(value: &str) -> String {
    let end = value.find(['(', '[']).unwrap_or(value.len());
    let school = value[..end]
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if school.is_empty() {
        value.to_string()
    } else {
        school.to_lowercase()
    }
}

/// The code of a share link (`set=<code>`), unless it is empty.
fn shared_set(query: Option<&str>) -> Option<String> {
    query
        .and_then(|q| query_pairs(q).find(|(key, _)| key == "set"))
        .map(|(_, code)| code)
        .filter(|code| !code.trim().is_empty())
}

/// Decoded `key=value` pairs. Pairs with undecodable escapes are skipped.
fn query_pairs(query: &str) -> impl Iterator<Item = (String, String)> + '_ {
    query
        .split('&')
        .filter(|p| !p.is_empty())
        .filter_map(|pair| {
            let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
            Some((percent_decode(key)?, percent_decode(value)?))
        })
}

/// Encodes everything except RFC 3986 unreserved characters.
pub fn percent_encode(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// Decodes `%XX` escapes and `+` as a space. Returns `None` for a bad escape or invalid UTF-8.
pub fn percent_decode(value: &str) -> Option<String> {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' => {
                let hex = value.get(i + 1..i + 3)?;
                out.push(u8::from_str_radix(hex, 16).ok()?);
                i += 3;
            }
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            byte => {
                out.push(byte);
                i += 1;
            }
        }
    }
    String::from_utf8(out).ok()
}

/// The current route, provided once by [`provide_route`].
pub fn use_route() -> ReadSignal<Route> {
    expect_context::<RouteContext>().read
}

#[derive(Clone, Copy)]
struct RouteContext {
    read: ReadSignal<Route>,
}

/// Creates the route signal from `location.hash` and keeps it in step with `hashchange`.
/// Call once, in the root component.
pub fn provide_route() {
    let (read, write) = signal(read_location_route());
    // Back and forward fire `hashchange` too, so the browser's history stays the only history.
    let handle = window_event_listener(leptos::ev::hashchange, move |event| {
        // Two links can change the hash before either event runs. Reading the latest address
        // twice would cancel its arrival frame and treat the second Books or Search update as
        // an in-page edit that leaves the previous page's scroll in place (#778).
        if let Ok(href) = window().location().href()
            && event.new_url() != href
        {
            return;
        }
        // Books → Settings → Books can queue two events with the final URL. The first
        // already scheduled the arrival for the live history entry. Keep its focus ticket
        // even if the frame has yet to activate scroll recording.
        let route = read_location_route();
        if read.with_untracked(|shown| *shown == route) && is_current_arrival() {
            return;
        }
        crate::focus_guard::begin_navigation();
        // Safari can carry the old offset through the one-screen loading view, even after
        // reporting zero there (#1272). Leave the long list at the top while it can still
        // scroll. The click saved its row and offset, and the new history entry has no id
        // yet, so this scroll cannot overwrite them. The arrival frame still owns the landing.
        if matches!(
            route,
            Route::Entry {
                anchor: None,
                section: None,
                ..
            }
        ) && read.with_untracked(|shown| matches!(shown, Route::Search { .. }))
            && browser_entry().is_none()
            && CONTINUE_AT.with_borrow(Option::is_none)
            && scrolled_to() > 1.0
        {
            scroll_to_top();
        }
        write.set(route);
    });
    on_cleanup(move || handle.remove());
    load_places(read);
    follow_disclosures();
    follow_reader();
    // iPhone Safari can expose the old Search offset at scrollend and
    // report only the clamped position on the next scroll (#1320).
    let end = window_event_listener_untyped("scrollend", |_| {
        correct_search_replay(browser_entry(), scrolled_to(), js::now_ms());
    });
    on_cleanup(move || end.remove());
    provide_context(RouteContext { read });
    // `replace` runs from async tasks that have no reactive owner, where `use_context` fails.
    ROUTE_WRITE.with(|cell| cell.set(Some(write)));
}

/// Retired URLs recover through the canonical destination without another history step.
fn read_location_route() -> Route {
    let hash = current_hash();
    let route = Route::parse(&hash);
    let legacy = hash.starts_with("#/bookmarks")
        || hash.starts_with("#/collection/")
        || hash.starts_with("#/browse/kind/rule")
        || hash.starts_with("#/browse/books")
        // The page that manages books used to live at `#/books/active`.
        || hash.starts_with("#/books/active")
        // Books had sort links; the one order is the list, and the address says so. A share link
        // from when the section sat on Books opens Manage books, and the address says so.
        || hash.starts_with("#/books?");
    if legacy
        && hash != route.href()
        && let Some(history) = web_sys::window().and_then(|window| window.history().ok())
    {
        replace_url_keeping_state(&history, &route.href());
    }
    route
}

thread_local! {
    static ROUTE_WRITE: std::cell::Cell<Option<WriteSignal<Route>>> = const { std::cell::Cell::new(None) };
}

pub fn current_hash() -> String {
    web_sys::window()
        .and_then(|w| w.location().hash().ok())
        .unwrap_or_default()
}

/// Whether the address already names another page than `shown`, the route on screen. A link changes
/// the address one event before the page follows. A write that waited for the end of the typing must
/// not land in that gap: it would replace the page that the reader opens.
pub fn is_leaving(shown: &Route) -> bool {
    *shown != Route::parse(&current_hash())
}

/// The DOM id of the Updates section on Settings.
pub const UPDATES_SECTION_ID: &str = "set-updates";

/// Settings, opened on its Updates section. The section is not a route of its own, so the query
/// names the place on the screen that the header action opens. [`Route::parse`] reads it as
/// [`Route::Settings`], which keeps every link, the history, and the route signal the same.
pub fn settings_updates_href() -> &'static str {
    "#/settings?section=updates"
}

/// Whether a Settings hash asks for the Updates section.
pub fn wants_updates_section(hash: &str) -> bool {
    Route::parse(hash) == Route::Settings
        && hash
            .split_once('?')
            .is_some_and(|(_, query)| query.split('&').any(|pair| pair == "section=updates"))
}

/// Attack routine, with the weapon form filled in from an entry. The weapon is a request and no
/// part of the route, so a version that does not know it opens the tool.
pub fn attack_weapon_href(weapon: &EntryId) -> String {
    with_text(&Route::AttackRoutine.href(), "weapon", weapon.as_str())
}

/// The weapon that an address of Attack routine asks for.
pub fn attack_weapon(hash: &str) -> Option<EntryId> {
    if Route::parse(hash) != Route::AttackRoutine {
        return None;
    }
    let (_, query) = hash.split_once('?')?;
    EntryId::parse(parse_text(Some(query), "weapon")).ok()
}

/// Pushes a history entry for a hash that [`Route`] does not fully describe, such as
/// [`settings_updates_href`].
pub fn navigate_hash(hash: &str) {
    if let Some(window) = web_sys::window() {
        let _ = window.location().set_hash(hash);
    }
}

/// Pushes a history entry, like clicking an anchor with `route.href()`.
pub fn navigate(route: &Route) {
    navigate_hash(&route.href());
}

/// Pushes a history entry for `route` and updates the route signal at once, so the page that
/// asked for it reads the new state in the same turn. A plain hash change reaches the signal one
/// event later, which a control that shows the route's state would miss. Back and Forward fire
/// `hashchange` as usual.
///
/// The new entry starts with no history state, on purpose. Its fields describe one entry:
/// `scrollId` is that entry's scroll offset. Copying it (as [`push_layer_entry`] does for the page
/// that is on screen) would give two entries one scroll offset.
pub fn push(route: &Route) {
    push_with_state(route, &wasm_bindgen::JsValue::NULL);
}

/// [`push`], with `level` in `field` of the new entry's history state ([`layer_level`] reads it). It
/// says how the reader came to this one entry; it is on the entry the moment it exists, so a click
/// that pushes nothing (one that asks for another tab) sets nothing, and no later page can read a
/// request that this entry never made. Level 0 is no mark.
pub fn push_at_level(route: &Route, field: &str, level: u32) {
    if level == 0 {
        return push(route);
    }
    let level = f64::from(level).into();
    push_with_state(
        route,
        &state_with(&wasm_bindgen::JsValue::NULL, field, &level),
    );
}

/// [`push_at_level`] with level 1, for a field that only says whether.
pub fn push_flagged(route: &Route, field: &str) {
    push_at_level(route, field, 1);
}

fn push_with_state(route: &Route, state: &wasm_bindgen::JsValue) {
    let Some(history) = web_sys::window().and_then(|w| w.history().ok()) else {
        return;
    };
    if history
        .push_state_with_url(state, "", Some(&route.href()))
        .is_err()
    {
        navigate(route);
        return;
    }
    if let Some(write) = ROUTE_WRITE.with(|cell| cell.get()) {
        crate::focus_guard::begin_navigation();
        write.set(read_location_route());
    }
}

/// Replaces the current history entry, such as while a search box types.
/// `replaceState` fires no `hashchange`, so this updates the route signal itself.
pub fn replace(route: &Route) {
    replace_with_state(route, &current_state());
}

/// Replaces the current history entry with a different page. The entry starts clean, so the page
/// gets its own scroll offset instead of the one of the page it replaces.
pub fn replace_as_new_page(route: &Route) {
    replace_with_state(route, &wasm_bindgen::JsValue::NULL);
}

fn replace_with_state(route: &Route, state: &wasm_bindgen::JsValue) {
    let Some(history) = web_sys::window().and_then(|w| w.history().ok()) else {
        return;
    };
    let _ = history.replace_state_with_url(state, "", Some(&route.href()));
    if let Some(write) = ROUTE_WRITE.with(|cell| cell.get()) {
        crate::focus_guard::begin_navigation();
        write.set(read_location_route());
    }
}

/// Rewrites the URL of the current entry and keeps its history state.
pub fn replace_url_keeping_state(history: &web_sys::History, url: &str) {
    let state = history.state().unwrap_or(wasm_bindgen::JsValue::NULL);
    let _ = history.replace_state_with_url(&state, "", Some(url));
}

// ---- history state ---------------------------------------------------------------------
//
// One object describes every history entry the app touches. Each owner reads and writes only its
// own field and copies the others: `scrollId` names the entry to `restore::Restore`, `searchSteps`
// says how far the page before a search is, and `dialog` marks the entries of a tool's full-screen
// dialog (`views::dialog_entries`). `{ scrollId: 7, searchSteps: 2 }` is one entry that has two.

const SCROLL_ID_FIELD: &str = "scrollId";
/// How many entries before this one the page stands that the reader searched from. Zero when the
/// app opened on the search, so that no page of the app is before it.
pub(crate) const SEARCH_STEPS_FIELD: &str = "searchSteps";
/// The field that marks the history entries of a tool's full-screen dialog (#971).
pub const DIALOG_FIELD: &str = "dialog";
/// The field that marks the history entry that holds a share link (#504): a number drawn once
/// for the entry (see [`mark_current_entry`]). Only that entry has it.
pub const SHARE_LINK_FIELD: &str = "shareLink";
fn state_field(state: &wasm_bindgen::JsValue, field: &str) -> Option<wasm_bindgen::JsValue> {
    if !state.is_object() {
        return None;
    }
    js_sys::Reflect::get(state, &field.into())
        .ok()
        .filter(|value| !value.is_undefined())
}

/// A copy of `state` with one field set. Any other field is kept; a state that is not an
/// object (none, or a string from an older build) starts an empty object.
fn state_with(
    state: &wasm_bindgen::JsValue,
    field: &str,
    value: &wasm_bindgen::JsValue,
) -> js_sys::Object {
    let copy = js_sys::Object::new();
    if let Some(source) = wasm_bindgen::JsCast::dyn_ref::<js_sys::Object>(state) {
        let _ = js_sys::Object::assign(&copy, source);
    }
    let _ = js_sys::Reflect::set(&copy, &field.into(), value);
    copy
}

fn current_state() -> wasm_bindgen::JsValue {
    web_sys::window()
        .and_then(|w| w.history().ok())
        .and_then(|history| history.state().ok())
        .unwrap_or(wasm_bindgen::JsValue::NULL)
}

/// True when the current history entry carries `field` set to true.
pub fn current_entry_has_flag(field: &str) -> bool {
    state_field(&current_state(), field).is_some_and(|value| value.is_truthy())
}

/// The mark that `field` holds on the current history entry, if the entry has one.
pub fn current_entry_mark(field: &str) -> Option<u32> {
    state_field(&current_state(), field)
        .and_then(|value| value.as_f64())
        .map(|value| value as u32)
}

/// Gives the current history entry a mark in `field`, or returns the one it already has. A mark
/// tells two entries apart that have the same route, which the address cannot: Back from a share
/// link lands on an entry whose address is the one the link was rewritten to. It lives in the
/// entry's history state, so Back, Forward and a reload keep it, and it is never zero.
pub fn mark_current_entry(field: &str) -> u32 {
    let mark = || (js_sys::Math::random() * f64::from(u32::MAX - 1)) as u32 + 1;
    current_entry_mark(field).unwrap_or_else(|| set_entry_mark(field, mark()))
}

/// Gives the current history entry this mark in `field`, and returns it.
pub fn set_entry_mark(field: &str, mark: u32) -> u32 {
    if let Some(history) = web_sys::window().and_then(|w| w.history().ok()) {
        let state = state_with(&current_state(), field, &f64::from(mark).into());
        let _ = history.replace_state(&state, "");
    }
    mark
}

/// The level of the layer whose history entry the browser is on, in `field`: 1 for a layer over the
/// page, 2 for a step inside it, and 0 on an entry that is no layer's.
pub fn layer_level(field: &str) -> u32 {
    state_field(&current_state(), field).map_or(0, |value| match value.as_f64() {
        Some(level) => level as u32,
        None => u32::from(value.is_truthy()),
    })
}

/// Pushes a history entry for a layer over the page that is on screen, with its level in `field`.
/// The first level is plain `true`. The entry keeps the scroll id of the page, so Back to it
/// restores the same offset, and the fields in `keep`, and nothing else: every other field of the
/// page's entry (a share link's mark, how Manage books was opened) says something about that one
/// entry, and a copy on this one would let a task that finishes later take the new entry for the
/// old one. Returns false when the browser refuses the push.
pub fn push_layer_entry(field: &str, level: u32, keep: &[&str]) -> bool {
    let Some(history) = web_sys::window().and_then(|w| w.history().ok()) else {
        return false;
    };
    let current = current_state();
    let mut state = js_sys::Object::new();
    for kept in std::iter::once(&SCROLL_ID_FIELD).chain(keep) {
        if let Some(value) = state_field(&current, kept) {
            state = state_with(&state, kept, &value);
        }
    }
    let mark = if level == 1 {
        wasm_bindgen::JsValue::TRUE
    } else {
        f64::from(level).into()
    };
    let state = state_with(&state, field, &mark);
    history.push_state_with_url(&state, "", None).is_ok()
}

/// Makes the entry of the page the first level of its layer, so that Back from the layer leaves the
/// page. An entry that has a level already, such as after a reload, keeps it.
pub fn take_entry_for_layer(field: &str) {
    if layer_level(field) == 0 {
        set_layer(field, &wasm_bindgen::JsValue::TRUE, &current_hash());
    }
}

/// Gives the entry back to the page. The address keeps no request that opened the layer.
pub fn leave_entry_to_page(field: &str) {
    let hash = current_hash();
    let page = hash.split('?').next().unwrap_or_default();
    set_layer(field, &wasm_bindgen::JsValue::UNDEFINED, page);
}

fn set_layer(field: &str, value: &wasm_bindgen::JsValue, url: &str) {
    if let Some(history) = web_sys::window().and_then(|w| w.history().ok()) {
        let state = state_with(&current_state(), field, value);
        let _ = history.replace_state_with_url(&state, "", Some(url));
    }
}

/// Goes back over `steps` history entries.
pub fn go_back_by(steps: u32) {
    if let Some(history) = web_sys::window().and_then(|w| w.history().ok()) {
        let _ = history.go_with_delta(-(steps as i32));
    }
}

/// Counts the way back to the page that the reader searched from: a choice of a kind or a filter is
/// an entry of the history, and `Cancel` leaves them all. Call it at each arrival. `first` is the
/// page that the app opened on.
pub fn count_search_steps(first: bool, route: &Route) {
    if !matches!(route, Route::Search { .. }) {
        SEARCH_STEPS.set(None);
        return;
    }
    let steps = current_entry_mark(SEARCH_STEPS_FIELD).unwrap_or_else(|| {
        let steps = match SEARCH_STEPS.get() {
            None => u32::from(!first),
            Some(0) => 0,
            Some(steps) => steps + 1,
        };
        set_entry_mark(SEARCH_STEPS_FIELD, steps)
    });
    SEARCH_STEPS.set(Some(steps));
}

/// Goes back to the page that the reader searched from. False when the app opened on the search.
pub fn leave_search() -> bool {
    let steps = current_entry_mark(SEARCH_STEPS_FIELD).unwrap_or(0);
    if steps > 0 {
        go_back_by(steps);
    }
    steps > 0
}

/// Whether the browser itself scrolls when it returns to the current history entry. An entry that
/// is pushed next takes the setting over.
pub fn browser_restores_scroll(on: bool) {
    if let Some(history) = web_sys::window().and_then(|w| w.history().ok()) {
        let mode = if on { "auto" } else { "manual" };
        let _ = js_sys::Reflect::set(&history, &"scrollRestoration".into(), &mode.into());
    }
}

thread_local! {
    /// The steps of the search on screen, see [`count_search_steps`]. `None` on any other page.
    static SEARCH_STEPS: Cell<Option<u32>> = const { Cell::new(None) };
    static RESTORE: RefCell<Restore> = RefCell::default();
    /// The page that Continue reading is about to open, and the place in it. It is no part of the
    /// address, so a copied link does not carry it. The next arrival takes it.
    static CONTINUE_AT: RefCell<Option<(Route, Place)>> = const { RefCell::new(None) };
    /// Whether [`settle`] runs in the next frame.
    static SETTLES: Cell<bool> = const { Cell::new(false) };
    /// The disclosures that a restore has opened or closed and that have yet to report it. Their
    /// rows are drawn after that report.
    static TOGGLING: RefCell<Vec<(web_sys::HtmlDetailsElement, LatePart)>> =
        const { RefCell::new(Vec::new()) };
    /// The focus as [`return_focus`] left it, and what it was told, while rows can still bring the
    /// control that the reader left by.
    static FOCUS: RefCell<Option<(FocusTicket, bool)>> = const { RefCell::new(None) };
    /// Where the page was when the app last held it, until the page moves from there.
    static HELD_AT: Cell<Option<f64>> = const { Cell::new(None) };
    /// Counts arrivals at a history entry, to open its disclosures once for each.
    static ARRIVALS: Cell<u32> = const { Cell::new(0) };
}

fn restore<T>(ask: impl FnOnce(&mut Restore) -> T) -> T {
    RESTORE.with_borrow_mut(ask)
}

/// The mark of the history entry that the browser is on. On Back and Forward it is already another
/// one while the page that is being left is still on screen.
pub fn browser_entry() -> Option<u32> {
    current_entry_mark(SCROLL_ID_FIELD)
}

/// Whether the browser is still on the history entry whose arrival the reader handled.
/// A new entry has no scroll id yet, even when its address matches the previous one.
pub fn is_current_arrival() -> bool {
    browser_entry().is_some_and(|entry| restore(|restore| restore.entry()) == Some(entry))
}

/// Whether the arrival frame of the history entry on screen has scrolled the page.
pub fn has_arrived() -> bool {
    browser_entry().is_some_and(|entry| restore(|restore| restore.has_arrived(entry)))
}

/// A cold load can leave only the loading message in the arrival frame.
/// Check once with the real title mounted, even if Safari sent no scroll event.
pub fn entry_rendered() {
    let Some(entry) = restore(|state| state.search_hit_mounted(js::now_ms())) else {
        return;
    };
    request_animation_frame(move || {
        if browser_entry() == Some(entry) {
            correct_search_replay(Some(entry), scrolled_to(), js::now_ms());
        }
    });
}

fn correct_search_replay(entry: Option<u32>, y: f64, now: f64) -> bool {
    let replayed = restore(|restore| restore.replayed_search(entry, y, now));
    if replayed {
        scroll_to_top();
    }
    replayed
}

/// Records the offset of the entry on screen. Call it from a window `scroll` listener.
pub fn remember_scroll() {
    let (entry, y) = (browser_entry(), scrolled_to());
    let now = js::now_ms();
    if correct_search_replay(entry, y, now) {
        return;
    }
    if restore(|restore| restore.scrolled(entry, y, now)) {
        if HELD_AT.get().is_some_and(|at| (y - at).abs() > 1.0) {
            hold_page(false);
        }
        reading_place::scrolled(y);
    }
}

/// Marks the history entry that a route change has just reached. An entry that this session
/// visited before (Back or Forward) returns the offset it was left at. A new entry gets a
/// scroll id in its history state, next to any other field, and returns `None`.
///
/// `route` is the page that was reached. A new entry for the page that [`continue_at`] asked for
/// opens at the place it named (see [`open_at_start`]).
pub fn arrive_at_entry(route: &Route, from_search: bool) -> Option<f64> {
    let entry = mark_current_entry(SCROLL_ID_FIELD);
    let names_place = route.anchor().is_some() || route.section().is_some();
    let asked = CONTINUE_AT.take().filter(|(to, _)| to == route);
    let opens_entry = matches!(route, Route::Entry { .. }) && !names_place && asked.is_none();
    let offset = restore(|restore| {
        let offset = restore.arrive(entry, names_place, asked.map(|(_, place)| place));
        if from_search && opens_entry && offset.is_none() {
            restore.watch_search_offset();
        }
        offset
    });
    ARRIVALS.set(ARRIVALS.get().wrapping_add(1));
    // The ones of the page before can be gone without a report.
    drop(TOGGLING.take());
    // While a new entry loads, the footer can replace a long results list in the viewport.
    // Don't let it become the browser's anchor when the text arrives above it (#1272).
    // The reader still owns the scroll immediately after the arrival frame.
    hold_page(restores_offset() || (opens_entry && offset.is_none()));
    offset
}

/// Ends the arrival frame, which has scrolled the page. A new visit is the reader's from then on.
/// On a return the app keeps the page at its place until its rows are there (see [`LatePart`]).
pub fn activate_arrival_scroll() {
    let y = scrolled_to();
    restore(|restore| restore.framed(y, js::now_ms()));
    if holds_offset() {
        hold_page(true);
        settle_later();
    } else if HELD_AT.get().is_some() {
        // Measure after open_at_start: its own scroll event must not release anchoring.
        HELD_AT.set(Some(y));
    }
    save_places(None);
}

/// The `sessionStorage` key of the places that a reload keeps. The browser drops them with the
/// history of the tab, which holds the marks of the entries.
const PLACES_KEY: &str = "cast-iron.places";

fn places() -> Option<web_sys::Storage> {
    web_sys::window()?.session_storage().ok().flatten()
}

thread_local! {
    /// The route on screen, for its address: the one in the browser can already be another.
    static SHOWN: Cell<Option<ReadSignal<Route>>> = const { Cell::new(None) };
}

fn shown_address() -> Option<String> {
    SHOWN.get()?.try_with_untracked(Route::href)
}

/// Writes the places for a reload. Storage that is blocked or full costs the places and no more.
fn save_places(row: Option<Control>) {
    if let Some(address) = shown_address()
        && let Some(text) = restore(|restore| restore.save(&address, row))
        && let Some(places) = places()
    {
        let _ = places.set_item(PLACES_KEY, &text);
    }
}

/// Reads the places that the page before a reload wrote, and writes them when the app goes out of
/// sight, comes back or closes. In between an arrival and the end of a restore write them; scrolling
/// never does.
fn load_places(shown: ReadSignal<Route>) {
    SHOWN.set(Some(shown));
    if let Some(address) = shown_address()
        && let Some(places) = places()
        && let Ok(Some(text)) = places.get_item(PLACES_KEY)
    {
        RESTORE.set(Restore::load(&text, &address));
    }
    for name in ["visibilitychange", "pagehide"] {
        let handle = window_event_listener_untyped(name, |_| {
            settle_holds();
            save_places(row_in_view());
        });
        on_cleanup(move || handle.remove());
    }
}

/// The first link in view under the bars. A link that sticks stands still while the page moves, so it
/// tells no place.
fn row_in_view() -> Option<Control> {
    use wasm_bindgen::JsCast;
    let top = crate::views::option_list::covered_to();
    let bottom = window().inner_height().ok()?.as_f64()?;
    let links = document()
        .query_selector_all(
            "main a[href]:not(.book-strip a, .letter-nav a, .entry-refs a, .page-index a)",
        )
        .ok()?;
    (0..links.length())
        .filter_map(|at| links.item(at)?.dyn_into::<web_sys::Element>().ok())
        .find(|link| {
            let place = link.get_bounding_client_rect();
            place.height() > 0.0 && place.top() >= top && place.top() < bottom
        })
        .and_then(|link| control_of(&link, true, ""))
}

/// Asks that the navigation to `route`, which follows at once, opens at `place` (#921).
pub fn continue_at(route: Route, place: Option<Place>) {
    CONTINUE_AT.set(place.map(|place| (route, place)));
}

/// Scrolls a newly opened page to the place that Continue reading asked for, or to the top. Call it
/// in the arrival frame. A page that is not in the document yet stays at the top until its rows are
/// there.
pub fn open_at_start() {
    let place = restore(|restore| restore.place());
    scroll_to_offset(
        place
            .and_then(|place| reading_place::offset_of(&place))
            .unwrap_or(0.0),
    );
}

/// Whether the page on screen was reached by Back or Forward to an offset it was left at. A focus
/// call that belongs to the arrival must then not scroll the page (#946).
pub fn restores_offset() -> bool {
    restore(|restore| restore.returned())
}

/// Whether the app holds the page at a place. The place counts the rows that are still to come, so
/// nothing else may move the page to make room for them (#1033).
pub fn holds_offset() -> bool {
    restore(|restore| restore.is_holding())
}

/// Stops the browser from scrolling by itself (scroll anchoring), or lets it again. The rule is in
/// `styles.css`. Rows that come above the text on screen make the browser scroll on with that text,
/// and the place that the app holds counts those rows already.
///
/// The end of the hold does not let it again: [`remember_scroll`] does, when the page has moved.
/// WebKit keeps the text that it followed before, and scrolls by all that has come above it since as
/// soon as it may. A scroll makes it choose anew.
fn hold_page(held: bool) {
    if let Some(page) = web_sys::window()
        .and_then(|window| window.document())
        .and_then(|document| document.document_element())
    {
        let _ = page.toggle_attribute_with_force("data-restoring", held);
    }
    HELD_AT.set(held.then(scrolled_to));
}

/// Keeps the reader's place while the page on screen is built again, such as after a choice of books
/// in another tab. Call it just before the change.
pub fn hold_place() {
    settle_holds();
    let (y, row) = (scrolled_to(), row_in_view());
    if restore(|restore| restore.hold(y, row, js::now_ms())) {
        hold_page(true);
        settle_later();
    }
}

/// Scrolls to the offset that the arrival restores, in its frame. The disclosures open first,
/// because the offset counts what they hold (#971).
pub fn restore_offset(y: f64) {
    reopen_disclosures();
    // The browser can have scrolled there already. The jump before this arrival is over all the same.
    mark_scroll();
    // An address that is rewritten on the entry on screen is no return to an old control.
    return_to(y, left_by().filter(|_| restores_offset()).as_ref());
}

/// The control that the reader left the page on screen by.
fn left_by() -> Option<Control> {
    browser_entry().and_then(|entry| restore(|restore| restore.known(entry)?.control.clone()))
}

const CHAPTER_HEADING: &str = ".chapter-head a";

/// A link that stays mounted while the text around it is drawn in batches.
/// Even another arrival at the same history entry can have a different link.
pub struct ReturnLink {
    arrival: u32,
    control: Control,
    node: web_sys::HtmlElement,
    top: f64,
}

impl ReturnLink {
    pub fn chapter_heading() -> Option<Self> {
        let control = left_by()?;
        let top = control.top?;
        let node = find(&control)?;
        node.matches(CHAPTER_HEADING).ok()?.then_some(Self {
            arrival: ARRIVALS.get(),
            control,
            node,
            top,
        })
    }

    pub fn held_at(&self, before: f64) -> bool {
        self.arrival == ARRIVALS.get()
            && holds_offset()
            && is_current_arrival()
            && restore(|state| state.follows_link(&self.control, before, js::now_ms()))
    }

    /// A shorter section can clamp the scroll at the new bottom of the page.
    /// Check ownership at the pre-draw offset, then measure the new layout.
    pub fn keep(&self, before: f64) {
        if !self.held_at(before) {
            return;
        }
        let top = self.node.get_bounding_client_rect().top();
        let y = scrolled_to() + top - self.top;
        if (scrolled_to() - y).abs() > 1.0 {
            scroll_to_offset(y);
        }
        let at = scrolled_to();
        restore(|state| state.link_drawn(y, at));
        HELD_AT.set(Some(at));
    }
}

/// Scrolls to the offset `y`, and from there by what the control that the reader left by is away
/// from its place in the view. The page can have a line above it that it did not have, such as
/// `Continue reading` on a book page after the first entry. The offset comes first, because a
/// control in a bar that sticks is at its place at every offset.
fn return_to(y: f64, control: Option<&Control>) {
    // Safari can clamp a scroll into the loading placeholder back to zero even
    // after the result has focus (#1272). Search's LatePart calls us again with
    // the rows in place, unless the reader has already taken over.
    if y > 0.0
        && document()
            .get_element_by_id(crate::views::list_controls::LIST_ID)
            .is_some_and(|list| list.has_attribute("data-search-loading"))
    {
        return;
    }
    let scroll = |y: f64| {
        if (scrolled_to() - y).abs() > 1.0 {
            scroll_to_offset(y);
        }
    };
    scroll(y);
    if let Some((control, top)) = control.and_then(|control| Some((find(control)?, control.top?))) {
        let place = control.get_bounding_client_rect();
        // One that is not drawn has no place.
        if place.height() > 0.0 {
            let wanted = scrolled_to() + place.top() - top;
            scroll(wanted);
            // The heading is often ready before the first batch of chapter text.
            if control.matches(CHAPTER_HEADING).unwrap_or(false) {
                restore(|state| state.link_drawn(wanted, scrolled_to()));
            }
        }
    }
    mark_section();
}

/// Marks the section of a class page when the page has returned to where a jump to the section in its
/// address ends (#956).
fn mark_section() {
    if landing().is_some() {
        return;
    }
    let Some(section) = Route::parse(&current_hash()).section() else {
        return;
    };
    let y = scrolled_to();
    if !scroll_to_section_with(section, false) {
        return;
    }
    let start = scrolled_to();
    if (start - y).abs() > 1.0 {
        scroll_to_offset(y);
        if (start - y).abs() <= crate::scroll_mark::NUDGE
            && let Some(target) = section_start(section)
        {
            mark_landing(Stop::Section(section), &target);
        }
    }
}

/// Rows of the page on screen that are still to come. A view takes one when it is built and moves it
/// into the work that draws the rows. Dropping it says that they are there or will never come, so a
/// view cannot forget the second half. The page is whole, and the scroll the reader's, when none is
/// left.
#[must_use]
pub struct LatePart(());

/// See [`LatePart`]. [`crate::views::util::local_resource`] takes one for its own rows.
pub fn late_part() -> LatePart {
    restore(Restore::part_added);
    LatePart(())
}

impl Drop for LatePart {
    fn drop(&mut self) {
        restore(Restore::part_done);
        if holds_offset() {
            settle_later();
        }
    }
}

/// Puts the page at its place again in the next frame, when the rows that have just come are drawn
/// and the parts inside them have said that they are still to come.
fn settle_later() {
    if !SETTLES.replace(true) {
        request_animation_frame(settle);
    }
}

fn settle() {
    SETTLES.set(false);
    let y = scrolled_to();
    let focus = FOCUS.take();
    if let Some((target, control)) = restore(|restore| restore.target(y, js::now_ms())) {
        reopen_disclosures();
        match target {
            Target::Offset(y) => return_to(y, control.as_ref()),
            Target::Place(place) => {
                if let Some(y) = reading_place::offset_of(&place)
                    && (scrolled_to() - y).abs() > 1.0
                {
                    scroll_to_offset(y);
                }
            }
            Target::Start { .. } => {}
        }
        if let Some((ticket, heading_first)) = focus
            && ticket.verdict() == Verdict::Proceed
        {
            place_focus(control.as_ref(), heading_first);
            FOCUS.set(Some((FocusTicket::take(), heading_first)));
        }
        let y = scrolled_to();
        if restore(|restore| restore.settled(y)) {
            FOCUS.set(None);
            reading_place::scrolled(y);
            save_places(row_in_view());
        }
        hold_page(true);
    }
}

/// The index of a long page (`views::page_index`), as a selector.
const PAGE_INDEX: &str = ".page-index";

const SHEET_RETURN: &str = "dialog.tool-sheets .tool-sheet:not([hidden]) .attack-sums > div";

/// The link or button that a click is on. Inside dialogs, only links in sheets rebuilt on
/// return can keep their place.
fn pressed_control(click: &web_sys::Event) -> Option<Control> {
    use wasm_bindgen::JsCast;
    let target = click.target()?.dyn_into::<web_sys::Element>().ok()?;
    let pressed = target.closest("a[href], button[id]").ok()??;
    let scope = if pressed.closest("dialog").ok()?.is_some() {
        let sum = pressed.closest(SHEET_RETURN).ok()??;
        // The same rule can be linked in both the attack and damage sums.
        if sum.previous_element_sibling().is_some() {
            "dialog.tool-sheets .tool-sheet:not([hidden]) .attack-sums > div:last-child a"
        } else {
            "dialog.tool-sheets .tool-sheet:not([hidden]) .attack-sums > div:first-child a"
        }
    } else {
        ""
    };
    // A key press on a link or button arrives as a click of no button.
    let quiet = click
        .dyn_ref::<web_sys::UiEvent>()
        .is_some_and(|click| click.detail() > 0);
    control_of(&pressed, quiet, scope)
}

/// The invoking link on a rebuilt sheet, before the dialog opens.
pub fn returning_sheet_link() -> Option<web_sys::HtmlElement> {
    let control = left_by()?;
    control
        .selector
        .starts_with(SHEET_RETURN)
        .then(|| find(&control))
        .flatten()
}

/// How to find the link or button `pressed` again.
fn control_of(pressed: &web_sys::Element, quiet: bool, scope: &str) -> Option<Control> {
    // An id is the better name: the link on a rule in the results can change after the list is drawn.
    let id = pressed.id();
    let (name, value) = match pressed.get_attribute("href") {
        Some(href) if id.is_empty() => ("href", href),
        _ => ("id", id),
    };
    let value = value.replace('\\', "\\\\").replace('"', "\\\"");
    let selector = format!("{scope}[{name}=\"{value}\"]");
    let same = document().query_selector_all(&selector).ok()?;
    let nth = (0..same.length()).find(|&nth| {
        same.item(nth)
            .is_some_and(|node| node.is_same_node(Some(pressed)))
    })?;
    let mut above = pressed.parent_element();
    // The index of a page scrolls by itself to the row that it marks.
    let mut in_scrolled_box =
        !scope.is_empty() || matches!(pressed.closest(PAGE_INDEX), Ok(Some(_)));
    // The last one is the page itself.
    while let Some(parent) = above.filter(|parent| parent.tag_name() != "HTML") {
        in_scrolled_box |= parent.scroll_top() > 0;
        above = parent.parent_element();
    }
    Some(Control {
        selector,
        nth,
        of: same.length(),
        top: (!in_scrolled_box).then(|| pressed.get_bounding_client_rect().top()),
        quiet,
    })
}

/// The control on the page as it is now. The page can have another link to the same address that it
/// did not have, such as `Continue reading` over the rows of a book. Then the control is the one
/// that is nearest to its place in the view.
fn find(control: &Control) -> Option<web_sys::HtmlElement> {
    use wasm_bindgen::JsCast;
    let same = document().query_selector_all(&control.selector).ok()?;
    let mut nth = control.nth;
    if let Some(top) = control.top
        && same.length() != control.of
    {
        let mut nearest = f64::INFINITY;
        for at in 0..same.length() {
            let place = same
                .item(at)?
                .unchecked_into::<web_sys::Element>()
                .get_bounding_client_rect();
            let away = (place.top() - top).abs();
            if place.height() > 0.0 && away < nearest {
                (nth, nearest) = (at, away);
            }
        }
    }
    same.item(nth)?.dyn_into().ok()
}

/// Puts the focus where the reader left it: on the link or button that they left the page by, so
/// that the next Tab goes on from there. The heading of the section in the address is the second
/// choice, or the first one with `heading_first`. Neither scrolls the page. Returns false when the
/// page has none of them.
fn place_focus(control: Option<&Control>, heading_first: bool) -> bool {
    use wasm_bindgen::JsCast;
    let heading = Route::parse(&current_hash())
        .section()
        .and_then(section_start)
        .and_then(|heading| heading.dyn_into::<web_sys::HtmlElement>().ok())
        .map(|heading| (heading, false));
    let left = control
        .filter(|control| !control.selector.starts_with(SHEET_RETURN))
        .and_then(|control| Some((find(control)?, control.quiet)));
    let target = if heading_first {
        heading.or(left)
    } else {
        left.or(heading)
    };
    let Some((target, quiet)) = target else {
        return false;
    };
    let options = web_sys::FocusOptions::new();
    options.set_prevent_scroll(true);
    if quiet {
        let _ = js_sys::Reflect::set(&options, &"focusVisible".into(), &false.into());
    }
    let _ = target.focus_with_options(&options);
    // A control that is hidden takes no focus.
    document().active_element().as_ref() == Some(&target)
}

/// [`place_focus`] in the arrival frame of Back or Forward, and again when more rows are there, for
/// as long as the reader leaves the focus alone. With `to_main`, `<main>` has the focus while the
/// page has nothing better.
pub fn return_focus(heading_first: bool, to_main: bool) {
    let control = left_by();
    if !place_focus(control.as_ref(), heading_first) && to_main {
        focus_main();
    }
    FOCUS.set(Some((FocusTicket::take(), heading_first)));
}

/// Drops the place that Back or Forward returned to, because the reader has started something else.
pub fn forget_restore() {
    restore(Restore::forget);
}

/// Tells the restore about everything that a reader does on the page. The listeners take the event
/// on its way down, before the page answers it.
fn follow_reader() {
    use wasm_bindgen::JsCast;
    let Some(window) = web_sys::window() else {
        return;
    };
    let acts = wasm_bindgen::closure::Closure::<dyn FnMut(web_sys::Event)>::new(
        move |event: web_sys::Event| {
            // Each of these can also be the gesture or the button for Back.
            let on_page = if let Some(wheel) = event.dyn_ref::<web_sys::WheelEvent>() {
                wheel.delta_y().abs() > wheel.delta_x().abs()
            } else if let Some(mouse) = event.dyn_ref::<web_sys::MouseEvent>() {
                mouse.button() <= 1
            } else if let Some(key) = event.dyn_ref::<web_sys::KeyboardEvent>() {
                let combined = key.alt_key() || key.ctrl_key() || key.meta_key();
                is_page_key(&key.key(), combined)
            } else {
                true
            };
            if on_page {
                let is_click = event.type_() == "click";
                let pressed = is_click.then(|| pressed_control(&event)).flatten();
                // A link that is pressed right after a scroll leaves the page before the scroll
                // event of that frame, so the press saves the offset too.
                restore(|restore| restore.reader_acts(pressed));
                if is_click {
                    remember_scroll();
                }
            }
        },
    );
    for name in ["wheel", "touchmove", "pointerdown", "keydown", "click"] {
        let _ = window.add_event_listener_with_callback_and_bool(
            name,
            acts.as_ref().unchecked_ref(),
            true,
        );
    }
    // The root component listens for the life of the page.
    acts.forget();
}

pub fn scrolled_to() -> f64 {
    web_sys::window()
        .and_then(|window| window.scroll_y().ok())
        .unwrap_or(0.0)
}

/// Keeps how much of a list the page on screen shows, for Back and Forward to its history entry
/// (#956, #971). The number is the page's own: Search counts its pages of results, and Home has 1
/// for the whole Starred list.
pub fn keep_shown(shown: u32) {
    if let Some(entry) = browser_entry() {
        restore(|restore| restore.left(entry).shown = Some(shown));
    }
}

/// What [`keep_shown`] kept for the history entry on screen. `None` for a new entry.
pub fn kept_shown() -> Option<u32> {
    let entry = browser_entry()?;
    restore(|restore| restore.known(entry)?.shown)
}

/// Moves a page that Back or Forward returned to to its place at `y`. The page has found the place by
/// what it shows, such as a heading, when the offset that the reader left counts other rows.
pub fn put_place(y: f64) {
    restore(|restore| restore.place_at(y));
    settle_later();
}

/// Whether the history entry on screen was left at an offset below its top. A page can ask before
/// the arrival has run.
pub fn returns_below_top() -> bool {
    browser_entry()
        .and_then(|entry| restore(|restore| restore.known(entry)?.y))
        .is_some_and(|y| y > 0.0)
}

/// Whether a list has to be as high as it was left, because the page returns to a place in it. On
/// Back between two parts of one page the list is built before the arrival is recorded.
pub fn returns_to_place() -> bool {
    restores_offset() || (!is_current_arrival() && returns_below_top())
}

// ---- open disclosures ------------------------------------------------------------------
//
// A page is built again on Back, and its disclosures are native `<details>` that start as the page
// draws them. What the reader opened is part of their place: the offset counts it (#971).

/// On a disclosure that a restore has seen: the number of that arrival. The page can stay built
/// from one arrival to the next.
const REOPENED: &str = "data-reopened";

/// Keeps the disclosures of a page as the reader leaves them. `toggle` does not bubble, so
/// the listener takes it on its way down.
fn follow_disclosures() {
    use wasm_bindgen::JsCast;
    let Some(window) = web_sys::window() else {
        return;
    };
    let toggled = wasm_bindgen::closure::Closure::<dyn FnMut(web_sys::Event)>::new(
        move |event: web_sys::Event| {
            let Some(target) = event
                .target()
                .and_then(|target| target.dyn_into::<web_sys::HtmlDetailsElement>().ok())
            else {
                return;
            };
            // One that the page draws open reports it too, so the element tells which one it is.
            TOGGLING.with_borrow_mut(|parts| {
                parts.retain(|(details, _)| !details.is_same_node(Some(&target)));
            });
            if !target.has_attribute(KEEP) {
                return;
            }
            let key = disclosure_key(&target);
            // A disclosure that the page draws open reports it too, a moment later.
            let drawn = target.open() && !target.has_attribute(REOPENED);
            let entry = browser_entry();
            restore(|restore| restore.disclose(entry, key, target.open(), drawn));
        },
    );
    let _ = window.add_event_listener_with_callback_and_bool(
        "toggle",
        toggled.as_ref().unchecked_ref(),
        true,
    );
    // The root component listens for the life of the page.
    toggled.forget();
}

/// The mark of a disclosure that the memory covers, on any page. Its value is an identifier that
/// does not change with the words or the counts in the summary. It tells the disclosure from the
/// others inside the same one: the path of the identifiers around it is the whole key.
const KEEP: &str = "data-keep";

fn disclosure_key(details: &web_sys::Element) -> String {
    let mut key = String::new();
    let mut at = Some(details.clone());
    while let Some(element) = at {
        if let Some(id) = element.get_attribute(KEEP) {
            key.push_str(&id);
            key.push('\n');
        }
        at = element.parent_element();
    }
    key
}

/// The disclosures on screen that the memory covers.
fn disclosures() -> Vec<web_sys::HtmlDetailsElement> {
    use wasm_bindgen::JsCast;
    let Some(list) = web_sys::window()
        .and_then(|window| window.document())
        .and_then(|document| document.query_selector_all("details[data-keep]").ok())
    else {
        return Vec::new();
    };
    (0..list.length())
        .filter_map(|index| list.item(index)?.dyn_into().ok())
        .collect()
}

/// Opens and closes the disclosures on screen as the reader left them at this history entry.
fn reopen_disclosures() {
    let left = browser_entry()
        .and_then(|entry| restore(|restore| Some(restore.known(entry)?.disclosures.clone())))
        .unwrap_or_default();
    if left.is_empty() {
        return;
    }
    let mark = ARRIVALS.get().to_string();
    for details in disclosures() {
        // Once: from then on the reader opens and closes it.
        if details.get_attribute(REOPENED).as_ref() == Some(&mark) {
            continue;
        }
        // Each one is marked, so that the reader's next toggle counts as theirs.
        let _ = details.set_attribute(REOPENED, &mark);
        let key = disclosure_key(&details);
        if let Some((_, open)) = left.iter().find(|(name, _)| *name == key)
            && details.open() != *open
        {
            details.set_open(*open);
            let part = late_part();
            TOGGLING.with_borrow_mut(|parts| parts.push((details, part)));
        }
    }
}

/// Replacing a whole subtree removes open details without a closing toggle.
/// Forget just those keys so Back cannot reopen a discarded sibling.
pub fn forget_disclosures_under(group: &str) {
    if let Some(entry) = browser_entry() {
        let suffix = format!("\n{group}\n");
        restore(|restore| {
            restore
                .left(entry)
                .disclosures
                .retain(|(key, _)| !key.ends_with(&suffix))
        });
    }
}

/// Keeps the disclosures as they are on screen, for a new history entry of a page that stays built,
/// such as after a section tab. No `toggle` tells about them, and the entry's offset counts them.
/// One that the entry before does not know is as the page draws it.
pub fn keep_disclosures() {
    let before = restore(|restore| restore.disclosed_before());
    if before.is_empty() {
        return;
    }
    let entry = browser_entry();
    for details in disclosures() {
        let (key, open) = (disclosure_key(&details), details.open());
        if before.iter().any(|(known, _)| *known == key) {
            restore(|restore| restore.disclose(entry, key, open, false));
        }
    }
}

/// [`arrive_at_entry`] for a route change that keeps the page on screen, such as a choice in a
/// filter menu. A new choice does not move the page, but its history entry is another one: without
/// its own scroll id, Back to it from another page would open it at the top (#945). Back and Forward
/// between two choices return the offset to go to, as they do between two pages.
pub fn stay_at_entry() -> Option<f64> {
    let y = scrolled_to();
    let entry = mark_current_entry(SCROLL_ID_FIELD);
    let offset = restore(|restore| restore.stay(entry, y));
    if offset.is_some() {
        ARRIVALS.set(ARRIVALS.get().wrapping_add(1));
        hold_page(true);
    } else if !holds_offset() {
        keep_disclosures();
    }
    offset
}

thread_local! {
    static SCROLL_GENERATION: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    static LANDED: RefCell<Option<Landing>> = const { RefCell::new(None) };
}

/// Counts explicit route scrolls, including those after an asynchronous render.
/// A layout correction measured before such a scroll no longer applies.
pub fn scroll_generation() -> u32 {
    SCROLL_GENERATION.with(std::cell::Cell::get)
}

fn mark_scroll() {
    SCROLL_GENERATION.with(|generation| generation.set(generation.get().wrapping_add(1)));
    LANDED.set(None);
}

/// A place on an entry page that the address can name: a section of a class page (`?s=`), or a
/// heading of the text (`?a=`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stop {
    Section(Section),
    Anchor(String),
}

impl Stop {
    /// The element that the place starts with, when it is on the page.
    pub fn element(&self) -> Option<web_sys::Element> {
        match self {
            Stop::Section(section) => section_start(*section),
            Stop::Anchor(anchor) => anchor_start(anchor),
        }
    }
}

/// Where a jump to a place left the page. It can stop short of the place at the end of the page.
#[derive(Debug, Clone, PartialEq)]
pub struct Landing {
    /// The place that the jump went to.
    pub stop: Stop,
    /// The scroll offset.
    pub y: f64,
    /// How far the page is scrolled past the start of the place. It is read together with the
    /// jump, because rows that arrive later can move the place before anything else looks.
    pub past: f64,
}

/// The landing of the last explicit route scroll, when that was a jump to a place.
pub fn landing() -> Option<Landing> {
    LANDED.with_borrow(Clone::clone)
}

fn mark_landing(stop: Stop, target: &web_sys::Element) {
    let landing = Landing {
        stop,
        y: web_sys::window()
            .and_then(|window| window.scroll_y().ok())
            .unwrap_or(0.0),
        past: -target.get_bounding_client_rect().top(),
    };
    LANDED.set(Some(landing));
}

pub fn scroll_to_offset(y: f64) {
    if let Some(window) = web_sys::window() {
        mark_scroll();
        window.scroll_to_with_x_and_y(0.0, y);
    }
}

pub fn go_back() {
    if let Some(history) = web_sys::window().and_then(|w| w.history().ok()) {
        let _ = history.back();
    }
}

/// Scrolls the element for this anchor into view. Content headings use `h-<key>`; the raw id is
/// the fallback for app elements such as `entry-related` and the browse letter groups.
/// Returns false when neither element is in the document yet.
pub fn scroll_to_anchor(anchor: &str) -> bool {
    scroll_to_anchor_with(anchor, false)
}

/// [`scroll_to_anchor`], with the focus moved to the heading for a jump inside the page on screen.
pub fn scroll_to_anchor_with(anchor: &str, focus: bool) -> bool {
    let Some(element) = anchor_start(anchor) else {
        return false;
    };
    open_enclosing_disclosure(&element);
    mark_scroll();
    // A sticky level heading can be a whole spell list away from its
    // original position. Scroll its section but keep focus on the heading.
    if element.class_list().contains("level-head")
        && let Some(group) = element.parent_element()
    {
        group.scroll_into_view();
    } else {
        element.scroll_into_view();
    }
    mark_landing(Stop::Anchor(anchor.to_string()), &element);
    if focus {
        focus_start(&element);
    }
    true
}

fn anchor_start(anchor: &str) -> Option<web_sys::Element> {
    let document = web_sys::window()?.document()?;
    document
        .get_element_by_id(&format!("h-{anchor}"))
        .or_else(|| document.get_element_by_id(anchor))
}

/// Opens the closed `<details>` that holds an element, so that scrolling to it lands on
/// something visible. A footnote marker in the spell columns of a class progression sits in
/// such a disclosure, and the way back from its note must reach it (#534). A target in no
/// disclosure is left alone. The `closest` call includes the element itself, so start at its
/// parent.
fn open_enclosing_disclosure(element: &web_sys::Element) {
    let Some(parent) = element.parent_element() else {
        return;
    };
    if let Ok(Some(details)) = parent.closest("details")
        && !details.has_attribute("open")
    {
        let _ = details.set_attribute("open", "");
    }
}

/// Whether the page on screen has the place `anchor`.
pub fn has_anchor(anchor: &str) -> bool {
    anchor_start(anchor).is_some()
}

/// The element that a class page's section starts with.
fn section_start(section: Section) -> Option<web_sys::Element> {
    let selector = format!("[data-class-section=\"{}\"]", section.slug());
    web_sys::window()?
        .document()?
        .query_selector(&selector)
        .ok()
        .flatten()
}

/// Scrolls to the start of a class page's section and puts focus on its heading, so that the
/// next Tab enters the section and a screen reader reads it. The target is the element that
/// carries `data-class-section`. Returns false when the page has no such element, which is the
/// case before the entry has rendered and on a class that lacks the section.
pub fn scroll_to_section(section: Section) -> bool {
    scroll_to_section_with(section, true)
}

/// [`scroll_to_section`], with the focus move optional: a scheduled frame passes `false` when
/// the reader has focused a control since (#419), and the page still scrolls.
pub fn scroll_to_section_with(section: Section, focus: bool) -> bool {
    let Some(target) = section_start(section) else {
        return false;
    };
    mark_scroll();
    target.scroll_into_view();
    mark_landing(Stop::Section(section), &target);
    if focus {
        focus_start(&target);
    }
    true
}

/// Puts the focus on the heading that a place starts with, without a scroll. A heading of the text
/// takes the focus only for this.
fn focus_start(target: &web_sys::Element) {
    use wasm_bindgen::JsCast;
    let Some(target) = target.dyn_ref::<web_sys::HtmlElement>() else {
        return;
    };
    if !target.has_attribute("tabindex") {
        let _ = target.set_attribute("tabindex", "-1");
    }
    let options = web_sys::FocusOptions::new();
    options.set_prevent_scroll(true);
    let _ = target.focus_with_options(&options);
}

/// Opens the page at the section that its address names, on a new visit. Back and Forward return to
/// the offset that the reader left (#956).
///
/// The arrival frame calls it, and an entry page that was not in the document then calls it again
/// when it is.
pub fn arrive_at_section(section: Section, focus: bool) {
    if !restores_offset() {
        scroll_to_section_with(section, focus);
    }
}

pub fn scroll_to_top() {
    scroll_to_offset(0.0);
}

#[cfg(test)]
mod tests {
    use super::*;

    // ---- one page or another ----

    fn screen() -> Screen {
        Screen {
            current: false,
            wide: false,
            book_pages: true,
            asked: false,
            indexed: |anchor| anchor == "in-index",
            holds: |anchor| anchor == "in-index" || anchor == "on-page",
        }
    }

    /// Each pair of addresses that is special: what the move is, and whether the page is built again.
    #[test]
    fn a_table_says_which_addresses_share_a_page() {
        use crate::views::book_tier::Tier;
        const KEPT: bool = false;
        const BUILT: bool = true;
        let at = |hash: &str| {
            let route = Route::parse(hash);
            assert!(!matches!(route, Route::NotFound(_)), "{hash}");
            route
        };
        let manage = |group, find: &str| Route::BooksManage {
            group,
            find: find.into(),
        };
        let arrived = Screen {
            current: true,
            ..screen()
        };
        let wide = Screen {
            wide: true,
            ..screen()
        };
        let asked = Screen {
            asked: true,
            ..screen()
        };
        let old_library = Screen {
            book_pages: false,
            ..screen()
        };
        let rows = [
            // Search.
            (
                at("#/search?q=fi"),
                at("#/search?q=fir"),
                screen(),
                Move::Same,
                KEPT,
            ),
            (
                at("#/search?q=fire"),
                at("#/search?q=fire&kind=spell"),
                screen(),
                Move::Same,
                KEPT,
            ),
            (
                at("#/search?q=fire"),
                at("#/search?q=fire"),
                arrived,
                Move::Same,
                KEPT,
            ),
            // The same address on another history entry is an arrival (#778).
            (
                at("#/search?q=fire"),
                at("#/search?q=fire"),
                screen(),
                Move::New,
                KEPT,
            ),
            (
                Route::Home,
                at("#/search?q=fire"),
                screen(),
                Move::New,
                BUILT,
            ),
            // A book: typing and a disclosure edit the entry, a part is another one.
            (
                at("#/browse/book/a?kind=feat"),
                at("#/browse/book/a?kind=feat&name=po"),
                arrived,
                Move::Same,
                KEPT,
            ),
            (
                at("#/browse/book/a"),
                at("#/browse/book/a?kind=feat"),
                screen(),
                Move::Part,
                KEPT,
            ),
            (
                at("#/browse/book/a?c=1"),
                at("#/browse/book/a?c=2"),
                screen(),
                Move::Part,
                KEPT,
            ),
            (
                at("#/browse/book/a"),
                at("#/browse/book/a"),
                screen(),
                Move::Part,
                KEPT,
            ),
            (
                at("#/browse/book/a"),
                at("#/browse/book/b"),
                arrived,
                Move::New,
                BUILT,
            ),
            (
                Route::Home,
                at("#/browse/book/a"),
                screen(),
                Move::New,
                BUILT,
            ),
            // The old address of a publication is the page of the book, if there is one.
            (
                Route::BrowseSource("a".into()),
                at("#/browse/book/a"),
                arrived,
                Move::New,
                KEPT,
            ),
            (
                Route::BrowseSource("a".into()),
                at("#/browse/book/a"),
                old_library,
                Move::New,
                BUILT,
            ),
            // Spell lists: the filters and the name are the list's, a level is a place on it.
            (
                at("#/spells/Wizard/3"),
                at("#/spells/Wizard/3?school=evocation"),
                screen(),
                Move::Same,
                KEPT,
            ),
            (
                at("#/spells/Wizard/3"),
                at("#/spells/Wizard/4"),
                screen(),
                Move::Section,
                KEPT,
            ),
            (
                at("#/spells/Wizard"),
                at("#/spells/Wizard/3"),
                screen(),
                Move::Section,
                KEPT,
            ),
            (
                at("#/spells/Wizard/3"),
                at("#/spells/Bard/3"),
                screen(),
                Move::New,
                BUILT,
            ),
            // Lists by kind that filter in place (#919). Another letter is a jump.
            (
                at("#/browse/kind/feat"),
                at("#/browse/kind/feat?facet=feat_type:Combat"),
                screen(),
                Move::Same,
                KEPT,
            ),
            (
                at("#/browse/kind/feat?letter=C"),
                at("#/browse/kind/feat?name=power"),
                screen(),
                Move::Same,
                KEPT,
            ),
            (
                at("#/browse/kind/creature"),
                at("#/browse/kind/creature?sort=cr"),
                screen(),
                Move::Same,
                KEPT,
            ),
            (
                at("#/browse/kind/feat"),
                at("#/browse/kind/feat?letter=C"),
                screen(),
                Move::New,
                KEPT,
            ),
            (
                at("#/browse/kind/feat"),
                at("#/browse/kind/feat?source=core-rulebook"),
                screen(),
                Move::New,
                BUILT,
            ),
            (
                at("#/browse/kind/creature"),
                Route::encounter_creatures(Vec::new()),
                screen(),
                Move::New,
                BUILT,
            ),
            // Lists of rules (#1168).
            (
                at("#/lists/occult-rituals"),
                at("#/lists/occult-rituals?name=a"),
                screen(),
                Move::Same,
                KEPT,
            ),
            (
                at("#/lists/occult-rituals"),
                at("#/lists/monster-rules"),
                screen(),
                Move::New,
                BUILT,
            ),
            // A disclosure edits the entry; a new visit arrives (#846).
            (
                at("#/feats/chains"),
                at("#/feats/chains?open=ref/feat/dodge"),
                arrived,
                Move::Same,
                KEPT,
            ),
            (
                at("#/feats/chains"),
                at("#/feats/chains?open=ref/feat/dodge"),
                screen(),
                Move::New,
                KEPT,
            ),
            (
                Route::QuickReference(QuickPlace::default()),
                Route::QuickReference(QuickPlace::of_group(1)),
                arrived,
                Move::Same,
                KEPT,
            ),
            (
                Route::QuickReference(QuickPlace::default()),
                Route::QuickReference(QuickPlace::of_group(1)),
                screen(),
                Move::New,
                KEPT,
            ),
            // Books and Manage books.
            (at("#/books"), at("#/books?q=a"), screen(), Move::Same, KEPT),
            (at("#/books?q=a"), at("#/books"), screen(), Move::Same, KEPT),
            (
                Route::BookRemoved("x".into()),
                at("#/books?q=a"),
                screen(),
                Move::Same,
                KEPT,
            ),
            (
                manage(None, ""),
                manage(None, "a"),
                screen(),
                Move::Same,
                KEPT,
            ),
            (
                manage(None, ""),
                manage(Some(Tier::Other), ""),
                screen(),
                Move::New,
                KEPT,
            ),
            (
                manage(None, ""),
                manage(Some(Tier::Other), ""),
                wide,
                Move::Same,
                KEPT,
            ),
            (at("#/books?q=a"), manage(None, "a"), wide, Move::New, BUILT),
            (
                Route::BooksSet("C".into()),
                manage(None, "a"),
                screen(),
                Move::Same,
                KEPT,
            ),
            // The answer to the question of a share link.
            (
                Route::BooksSet("C".into()),
                manage(None, ""),
                screen(),
                Move::New,
                KEPT,
            ),
            // A class page: choices of its lists stay, a section is a jump.
            (
                at("#/entry/x/y?s=archetypes"),
                at("#/entry/x/y?s=archetypes&keep=a"),
                screen(),
                Move::Same,
                KEPT,
            ),
            (
                at("#/entry/x/y?s=options"),
                at("#/entry/x/y?s=options&find=bl"),
                screen(),
                Move::Same,
                KEPT,
            ),
            (
                at("#/entry/x/y"),
                at("#/entry/x/y?replaces=greed"),
                screen(),
                Move::Same,
                KEPT,
            ),
            (
                at("#/entry/x/y"),
                at("#/entry/x/y?s=features"),
                screen(),
                Move::Section,
                KEPT,
            ),
            (
                at("#/entry/x/y?a=in-index"),
                at("#/entry/x/y"),
                screen(),
                Move::Section,
                KEPT,
            ),
            (
                at("#/entry/x/y"),
                at("#/entry/x/y?a=in-index"),
                screen(),
                Move::Section,
                KEPT,
            ),
            // An entry without an index is built at the place, also when a note led to it.
            (
                at("#/entry/x/y"),
                at("#/entry/x/y?a=on-page"),
                screen(),
                Move::New,
                BUILT,
            ),
            (
                at("#/entry/x/y"),
                at("#/entry/x/y?a=on-page"),
                asked,
                Move::Section,
                BUILT,
            ),
            (
                at("#/entry/x/y"),
                at("#/entry/x/y?book=b"),
                screen(),
                Move::New,
                BUILT,
            ),
            (
                at("#/entry/x/y"),
                at("#/entry/x/z?a=in-index"),
                asked,
                Move::New,
                BUILT,
            ),
            // A chapter draws its text in parts, and each place of it is on the page or is not.
            (
                at("#/browse/book/a/combat"),
                at("#/browse/book/a/combat?a=on-page"),
                screen(),
                Move::Section,
                KEPT,
            ),
            (
                at("#/browse/book/a/combat?a=on-page"),
                at("#/browse/book/a/combat"),
                screen(),
                Move::Section,
                KEPT,
            ),
            (
                at("#/browse/book/a/combat"),
                at("#/browse/book/a/combat?a=gone"),
                screen(),
                Move::New,
                BUILT,
            ),
            (
                at("#/browse/book/a/combat"),
                at("#/browse/book/a/magic"),
                screen(),
                Move::New,
                BUILT,
            ),
            // Pages that write no address.
            (Route::Home, Route::Settings, wide, Move::New, BUILT),
            (Route::Settings, Route::Settings, screen(), Move::New, KEPT),
        ];
        for (from, to, screen, expected, built) in rows {
            let pair = format!("{from:?} -> {to:?}");
            let moved = page_move(&from, &to, screen);
            assert_eq!(moved, expected, "{pair}");
            let shown = page_key(None, &from, screen);
            assert_eq!(
                page_key(Some(&shown), &to, screen) != shown,
                built,
                "{pair}"
            );
            assert!(
                moved != Move::Same || !built,
                "the page on screen is built again: {pair}"
            );
        }
    }

    fn id(s: &str) -> EntryId {
        EntryId::parse(s).unwrap()
    }

    #[test]
    fn list_warnings_distinguish_lost_choices_from_normalization() {
        for (hash, dropped) in [
            ("#/search?q=&sections=0&kind=spell&tracking=yes", false),
            ("#/spells/Wizard?school=evoc%2", true),
            ("#/search?source=legacy%XX", true),
            ("#/search?kind=spell&kind=obsolete", true),
            ("#/browse/kind/creature?name=&sort=name&pick=private", false),
            (
                "#/browse/kind/creature?facet=size:Huge&scope=stat&sort=cr",
                false,
            ),
            ("#/browse/kind/creature?sort=obsolete", true),
            ("#/browse/kind/creature?facet=malformed", true),
            ("#/spells/Wizard?school=Evocation&school=evocation", false),
        ] {
            let hash = format!("{hash}&shared=1");
            let params = list_parameters(&Route::parse(&hash), &hash);
            assert!(params.shared);
            assert_eq!(params.dropped, dropped, "{hash}");
        }
    }

    fn round_trip(route: Route) {
        assert_eq!(Route::parse(&route.href()), route, "{}", route.href());
    }

    #[test]
    fn the_alternate_traits_of_a_race_page_are_in_its_address() {
        let race = |anchor: Option<&str>, replaces: Option<&str>, picks: &[&str]| Route::Entry {
            id: id("ref/race/elf"),
            anchor: anchor.map(str::to_string),
            book: None,
            chain: None,
            section: None,
            arch: ArchFilter {
                cart: Box::new(CartChoice {
                    fits: false,
                    replaces: replaces.map(str::to_string),
                    picks: picks.iter().map(ToString::to_string).collect(),
                }),
                ..Default::default()
            },
        };
        let shared = race(
            None,
            None,
            &["ref/racial-trait/elf/fleet-footed", "tremorsense"],
        );
        round_trip(shared.clone());
        round_trip(race(Some("rel-traits"), Some("elven-magic"), &[]));
        // Another choice at the same place keeps the page where it is.
        let bare = race(None, None, &[]);
        assert!(shared.only_cart_differs(&bare) && bare.only_cart_differs(&shared));
        assert!(!bare.only_cart_differs(&bare));
        assert!(!bare.only_cart_differs(&race(Some("rel-traits"), Some("elven-magic"), &[])));
        // One id counts once, and a link has a limit.
        let many: String = (0..99).map(|n| format!("&pick=x{n}&pick=x0")).collect();
        let Route::Entry { arch, .. } = Route::parse(&format!("#/entry/ref/race/elf?{many}"))
        else {
            panic!("an entry");
        };
        assert_eq!(arch.cart.picks.len(), MAX_IN_LINK);
    }

    #[test]
    fn simple_routes_round_trip() {
        for route in [
            Route::Home,
            Route::Quick,
            Route::QuickReference(QuickPlace::default()),
            Route::QuickReference(QuickPlace::of_group(2)),
            Route::Spellcasting,
            Route::AttackRoutine,
            Route::Dice,
            Route::FractionalBonuses,
            Route::Encounter,
            Route::Settings,
            Route::About,
            Route::Diagnostics,
            Route::Legal,
            Route::browse_kind(EntryKind::Spell),
            Route::BrowseSource("core-rulebook".into()),
            Route::books(),
            Route::books_manage(),
            Route::BooksSet("1ABC-DEF2".into()),
            Route::Spells,
            Route::feat_chains(),
            Route::FeatChains {
                open: Some(EntryId::parse("ref/feat/power-attack").unwrap()),
            },
        ] {
            round_trip(route);
        }
    }

    #[test]
    fn form_addresses_keep_the_spell_and_choices() {
        use crate::forms::Spell;
        round_trip(Route::Forms {
            spell: Spell::Polymorph,
            facets: vec![("ability".into(), "low-light vision".into())],
            name: "red fox".into(),
        });
        round_trip(Route::Form {
            spell: Spell::Second,
            id: EntryId::parse("ref/monster/wolf").unwrap(),
        });
    }

    #[test]
    fn a_rule_list_has_an_address_of_its_own_with_its_choices_and_name() {
        let rituals = Route::RuleList {
            list: RuleListPage::Rituals,
            facets: vec![
                ("ritual_level".into(), "4".into()),
                ("school".into(), "abjuration".into()),
            ],
            name: "camp & ward".into(),
        };
        assert_eq!(
            rituals.href(),
            "#/lists/occult-rituals?facet=ritual_level:4&facet=school:abjuration&name=camp%20%26%20ward"
        );
        round_trip(rituals);
        round_trip(Route::rule_list(RuleListPage::MonsterRules));
        assert_eq!(
            Route::parse("#/lists/monster-rules"),
            Route::rule_list(RuleListPage::MonsterRules)
        );
        assert!(matches!(
            Route::parse("#/lists/nonesuch"),
            Route::NotFound(_)
        ));
    }

    #[test]
    fn stat_scope_only_applies_to_creatures_and_survives_list_choices() {
        for adds in [false, true] {
            let route =
                Route::browse_kind_facets(EntryKind::Creature, vec![("cr".into(), "8".into())])
                    .with_adds(adds)
                    .with_stat_blocks(true)
                    .with_name("Trample".into())
                    .with_sort(ListSort::RatingDown);
            round_trip(route.clone());
            round_trip(route.with_name(String::new()));
        }
        assert_eq!(
            Route::parse("#/browse/kind/feat?scope=stat"),
            Route::browse_kind(EntryKind::Feat)
        );
    }

    #[test]
    fn kind_routes_carry_the_selected_letter() {
        let plain = Route::browse_kind(EntryKind::Spell);
        assert_eq!(plain.href(), "#/browse/kind/spell");
        round_trip(plain.clone());
        let letter = Route::browse_kind_letter(EntryKind::Spell, 'F');
        assert_eq!(letter.href(), "#/browse/kind/spell?l=F");
        round_trip(letter);
        let other = Route::browse_kind_letter(EntryKind::Feat, '#');
        assert_eq!(other.href(), "#/browse/kind/feat?l=%23");
        round_trip(other);
        // A lower-case selector and unknown parameters are accepted; a bad selector is ignored.
        assert_eq!(
            Route::parse("#/browse/kind/spell?l=f&zz=1"),
            Route::browse_kind_letter(EntryKind::Spell, 'F')
        );
        for bad in ["", "ff", "1", "-"] {
            assert_eq!(
                Route::parse(&format!("#/browse/kind/spell?l={bad}")),
                plain,
                "{bad:?}"
            );
        }
    }

    #[test]
    fn kind_routes_carry_a_source_with_letter_and_facets_in_every_combination() {
        let facets = vec![("feat_type".to_string(), "Combat".to_string())];
        for source in [None, Some("core-rulebook".to_string())] {
            for group in [None, Some(GroupKey::Letter('B'))] {
                for facets in [Vec::new(), facets.clone()] {
                    let route = Route::BrowseKind {
                        kind: EntryKind::Feat,
                        group,
                        facets,
                        source: source.clone(),
                        name: String::new(),
                        sort: ListSort::Name,
                        stat_blocks: false,
                        adds: false,
                    };
                    round_trip(route);
                }
            }
        }
        let source = Route::browse_kind(EntryKind::Spell).with_source(Some("core-rulebook".into()));
        assert_eq!(source.href(), "#/browse/kind/spell?source=core-rulebook");
        assert_eq!(
            Route::parse("#/browse/kind/spell?source=core-rulebook"),
            source
        );
        // A source and a facet keep each other, in either parameter order.
        let both = Route::browse_kind_facets(
            EntryKind::Spell,
            vec![("school".into(), "evocation".into())],
        )
        .with_source(Some("core-rulebook".into()));
        assert_eq!(
            both.href(),
            "#/browse/kind/spell?source=core-rulebook&facet=school:evocation"
        );
        round_trip(both.clone());
        assert_eq!(
            Route::parse("#/browse/kind/spell?facet=school:evocation&source=core-rulebook"),
            both
        );
        // Removing the book filter keeps the letter and the facets.
        assert_eq!(
            both.with_letter('C').with_source(None).href(),
            "#/browse/kind/spell?facet=school:evocation&l=C"
        );
        // An empty or undecodable source is no filter, never an error.
        assert_eq!(
            Route::parse("#/browse/kind/spell?source="),
            Route::browse_kind(EntryKind::Spell)
        );
        assert_eq!(
            Route::parse("#/browse/kind/spell?source=%FF"),
            Route::browse_kind(EntryKind::Spell)
        );
        // An unknown book is still the kind list, not a missing page.
        assert_eq!(
            Route::parse("#/browse/kind/spell?source=no-such-book"),
            Route::BrowseKind {
                kind: EntryKind::Spell,
                group: None,
                facets: Vec::new(),
                source: Some("no-such-book".into()),
                name: String::new(),
                sort: ListSort::Name,
                stat_blocks: false,
                adds: false,
            }
        );
    }

    #[test]
    fn the_list_that_adds_to_the_encounter_has_the_choices_of_the_creature_list() {
        let list = Route::encounter_creatures(vec![("cr".into(), "1/2".into())])
            .with_sort(ListSort::RatingDown)
            .with_name("bat".into());
        assert_eq!(
            list.href(),
            "#/quick/encounter/creatures?facet=cr:1%2F2&name=bat&sort=cr-desc"
        );
        round_trip(list.clone());
        round_trip(Route::encounter_creatures(Vec::new()));
        assert_ne!(list, list.clone().with_adds(false));
        // It has the creatures of every book that is on.
        assert_eq!(
            Route::parse("#/quick/encounter/creatures?source=bestiary"),
            Route::encounter_creatures(Vec::new())
        );
    }

    #[test]
    fn a_kind_route_carries_several_values_of_a_field_and_a_name() {
        let list = Route::browse_kind_facets(
            EntryKind::Feat,
            vec![
                ("feat_type".into(), "Combat".into()),
                ("feat_type".into(), "Teamwork".into()),
            ],
        )
        .with_name("two-weapon ".into());
        assert_eq!(
            list.href(),
            "#/browse/kind/feat?facet=feat_type:Combat&facet=feat_type:Teamwork&name=two-weapon%20"
        );
        assert_eq!(Route::parse(&list.href()), list);
        let letter = list.with_letter('T');
        assert_eq!(Route::parse(&letter.href()), letter);
        let book = letter.with_source(Some("core-rulebook".into()));
        assert_eq!(Route::parse(&book.href()), book);
        // A blank name is no filter, and an old link has none.
        assert_eq!(
            Route::browse_kind(EntryKind::Feat)
                .with_name("  ".into())
                .href(),
            "#/browse/kind/feat"
        );
        assert_eq!(
            Route::parse("#/browse/kind/feat?facet=feat_type:Combat"),
            Route::browse_kind_facets(EntryKind::Feat, vec![("feat_type".into(), "Combat".into())])
        );
    }

    #[test]
    fn a_kind_route_carries_its_order_and_the_open_rating() {
        let undead = Route::browse_kind_facets(
            EntryKind::Creature,
            vec![("creature_type".into(), "undead".into())],
        );
        let up = undead.with_letter('B').with_sort(ListSort::RatingUp);
        // Another order opens its first group, and the same order keeps the open one.
        assert_eq!(
            up.href(),
            "#/browse/kind/creature?facet=creature_type:undead&sort=cr"
        );
        round_trip(up.clone());
        for (value, slug) in [("1/2", "1%2F2"), ("12", "12")] {
            let open = up.with_group(Some(GroupKey::Rating(ChallengeRating::parse(value))));
            assert!(
                open.href().ends_with(&format!("&sort=cr&l={slug}")),
                "{}",
                open.href()
            );
            round_trip(open.clone());
            assert_eq!(open.clone().with_sort(ListSort::RatingUp), open);
        }
        round_trip(
            undead
                .with_sort(ListSort::RatingDown)
                .with_group(Some(GroupKey::Rating(None))),
        );
        // A letter is no rating, a rating is no letter, and an unknown order is A to Z.
        assert_eq!(
            Route::parse("#/browse/kind/creature?sort=cr&l=B"),
            Route::browse_kind(EntryKind::Creature).with_sort(ListSort::RatingUp)
        );
        assert_eq!(
            Route::parse("#/browse/kind/creature?sort=hp&l=12"),
            Route::browse_kind(EntryKind::Creature)
        );
    }

    #[test]
    fn kind_routes_carry_facets_in_the_url_and_keep_them_with_a_letter() {
        let combat =
            Route::browse_kind_facets(EntryKind::Feat, vec![("feat_type".into(), "Combat".into())]);
        assert_eq!(combat.href(), "#/browse/kind/feat?facet=feat_type:Combat");
        round_trip(combat.clone());
        let lettered = combat.with_letter('B');
        assert_eq!(
            lettered.href(),
            "#/browse/kind/feat?facet=feat_type:Combat&l=B"
        );
        round_trip(lettered);
        // A value with a space or a symbol is encoded, and the first ':' splits the pair.
        let spaced = Route::browse_kind_facets(
            EntryKind::Feat,
            vec![("feat_type".into(), "Armor Mastery: Heavy".into())],
        );
        assert_eq!(
            spaced.href(),
            "#/browse/kind/feat?facet=feat_type:Armor%20Mastery%3A%20Heavy"
        );
        round_trip(spaced);
        // The parameters may come in either order, and a pair with no ':' is ignored.
        assert_eq!(
            Route::parse("#/browse/kind/feat?l=b&facet=feat_type:combat&facet=broken"),
            Route::BrowseKind {
                kind: EntryKind::Feat,
                group: Some(GroupKey::Letter('B')),
                facets: vec![("feat_type".into(), "combat".into())],
                source: None,
                name: String::new(),
                sort: ListSort::Name,
                stat_blocks: false,
                adds: false,
            }
        );
        // Two fields narrow one list together, in the order they were chosen.
        let two = Route::browse_kind_facets(
            EntryKind::Creature,
            vec![
                ("creature_type".into(), "dragon".into()),
                ("cr".into(), "10".into()),
            ],
        );
        assert_eq!(
            two.href(),
            "#/browse/kind/creature?facet=creature_type:dragon&facet=cr:10"
        );
        round_trip(two);
        // Search keeps its own href with the same pairs.
        assert_eq!(
            Route::Search {
                q: "grapple".into(),
                kinds: vec![EntryKind::Feat],
                sources: vec!["core".into()],
                facets: vec![("feat_type".into(), "Combat".into())],
                linked: None,
                sections: false,
            }
            .href(),
            "#/search?q=grapple&kind=feat&source=core&facet=feat_type:Combat"
        );
    }

    #[test]
    fn books_has_one_order_and_old_sort_links_open_it() {
        assert_eq!(Route::books().href(), "#/books");
        assert_eq!(Route::parse("#/books"), Route::books());
        // `?sort=` belonged to sort links that no longer exist. A bookmark must not break, and
        // it must not become a second route or a second history entry.
        for hash in [
            "#/books?sort=category",
            "#/books?sort=date",
            "#/books?sort=library",
            "#/books?sort=title",
            "#/books?sort=",
            "#/books?other=date",
            "#/browse/books",
            "#/browse/books?sort=date",
        ] {
            assert_eq!(Route::parse(hash), Route::books(), "{hash}");
        }
        assert_eq!(Route::parse("#/books?sort=date").href(), "#/books");
    }

    #[test]
    fn books_and_manage_books_keep_the_find_text_in_q() {
        let books = |find: &str| Route::Books { find: find.into() };
        let manage = |find: &str| Route::BooksManage {
            group: None,
            find: find.into(),
        };
        for group in Tier::ALL {
            round_trip(Route::BooksManage {
                group: Some(group),
                find: "a b".into(),
            });
        }
        assert_eq!(Route::parse("#/books/manage/nonesuch"), manage(""));
        assert_eq!(books("bestiary").href(), "#/books?q=bestiary");
        assert_eq!(manage("bestiary").href(), "#/books/manage?q=bestiary");
        assert_eq!(Route::parse("#/books?q=bestiary"), books("bestiary"));
        assert_eq!(
            Route::parse("#/books/manage?q=bestiary"),
            manage("bestiary")
        );
        // The old address of Manage books takes the text too, and the old sort is ignored beside it.
        assert_eq!(Route::parse("#/books/active?q=a"), manage("a"));
        assert_eq!(Route::parse("#/books?sort=date&q=a"), books("a"));
        // Characters that mean something in an address survive the round trip.
        for text in ["a&b#c+d é", "x=y", "100%", "  spaced  ", "Pathfinder #1"] {
            round_trip(books(text));
            round_trip(manage(text));
            assert!(!books(text).href()[1..].contains(['#', ' ', 'é']), "{text}");
        }
        // A blank or empty text is no search, and the address drops it.
        for hash in ["#/books?q=", "#/books?q=%20%20"] {
            assert_eq!(Route::parse(hash), Route::books(), "{hash}");
        }
        assert_eq!(books("  ").href(), "#/books");
        assert_eq!(Route::parse("#/books/manage?q="), Route::books_manage());
        // Only the first text counts.
        assert_eq!(Route::parse("#/books?q=a&q=b"), books("a"));
        // A share link is Manage books with a question and keeps its code, not a search.
        assert_eq!(
            Route::parse("#/books/manage?set=1ABC&q=a"),
            Route::BooksSet("1ABC".into())
        );
    }

    #[test]
    fn manage_books_has_its_own_route_and_keeps_the_old_address() {
        assert_eq!(Route::books_manage().href(), "#/books/manage");
        round_trip(Route::books_manage());
        assert_eq!(Route::parse("#/books/manage"), Route::books_manage());
        assert_eq!(Route::parse("#/books/manage/"), Route::books_manage());
        // The old address still opens the same page.
        assert_eq!(Route::parse("#/books/active"), Route::books_manage());
        assert_eq!(Route::parse("#/books/active/"), Route::books_manage());
        assert_eq!(Route::parse("#/books/active").href(), "#/books/manage");
        // The page takes no sort; a stray query does not change the route.
        assert_eq!(
            Route::parse("#/books/manage?sort=date"),
            Route::books_manage()
        );
        // A share link opens Manage books with the code (#408); a sort link or an empty code is
        // Books or Manage books. A link made while the section sat on Books means the same.
        assert_eq!(
            Route::parse("#/books/manage?set=1ABC-DEF2"),
            Route::BooksSet("1ABC-DEF2".into())
        );
        assert_eq!(
            Route::BooksSet("1ABC-DEF2".into()).href(),
            "#/books/manage?set=1ABC-DEF2"
        );
        assert_eq!(
            Route::parse("#/books?set=1ABC-DEF2"),
            Route::BooksSet("1ABC-DEF2".into())
        );
        assert_eq!(Route::parse("#/books?set="), Route::books());
        assert_eq!(Route::parse("#/books/manage?set="), Route::books_manage());
        assert_eq!(Route::parse("#/books?sort=date"), Route::books());
        assert_eq!(
            Route::parse("#/books?sort=date&set=1ABC"),
            Route::BooksSet("1ABC".into())
        );
        assert_eq!(
            Route::parse("#/books/active?sort=date"),
            Route::books_manage()
        );
        // Other paths under /books are not this page.
        assert!(matches!(Route::parse("#/books/other"), Route::NotFound(_)));
    }

    #[test]
    fn legacy_bookmark_and_collection_urls_open_home() {
        assert_eq!(Route::parse("#/bookmarks"), Route::Home);
        assert_eq!(Route::parse("#/bookmarks/"), Route::Home);
        assert_eq!(Route::parse("#/collection/old%20collection"), Route::Home);
    }

    #[test]
    fn the_browse_hub_url_opens_home() {
        for hash in ["#/browse", "#/browse/", "#/browse?x=1"] {
            assert_eq!(Route::parse(hash), Route::Home, "{hash}");
        }
    }

    #[test]
    fn book_routes_carry_the_chapter_path_one_based() {
        let kind = |name: &str, sort| Route::BookKind {
            source: "inner-sea-gods".into(),
            kind: EntryKind::ClassOption,
            name: name.into(),
            sort,
        };
        for (route, href) in [
            (
                kind("", ListSort::Name),
                "#/browse/book/inner-sea-gods?kind=class_option",
            ),
            (
                kind("fire & ash", ListSort::Page),
                "#/browse/book/inner-sea-gods?kind=class_option&name=fire%20%26%20ash&sort=page",
            ),
        ] {
            assert_eq!(route.href(), href);
            assert_eq!(Route::parse(href), route);
        }
        // An unknown kind opens the book, and a saved row wins over a kind.
        for (href, chapter) in [
            ("#/browse/book/b?kind=nonesuch", None),
            (
                "#/browse/book/b?c=2&kind=feat",
                Some(ContentsRow::Position(vec![1])),
            ),
        ] {
            assert_eq!(
                Route::parse(href),
                Route::Book {
                    source: "b".into(),
                    chapter,
                }
            );
        }
        let plain = Route::Book {
            source: "core-rulebook".into(),
            chapter: None,
        };
        assert_eq!(plain.href(), "#/browse/book/core-rulebook");
        round_trip(plain);
        let deep = Route::Book {
            source: "core-rulebook".into(),
            chapter: Some(ContentsRow::Position(vec![6, 0, 11])),
        };
        assert_eq!(deep.href(), "#/browse/book/core-rulebook?c=7.1.12");
        round_trip(deep.clone());
        // The page scrolls to the row itself once it has resolved the address.
        assert_eq!(deep.anchor(), None);
        // Old links to a publication and links without a chapter still parse.
        assert_eq!(
            Route::parse("#/browse/book/core-rulebook?c="),
            Route::Book {
                source: "core-rulebook".into(),
                chapter: None
            }
        );
        // A malformed or zero-based path is ignored, not an error.
        for bad in ["0", "1..2", "a", "1.0", "-1", "99999999"] {
            assert_eq!(
                Route::parse(&format!("#/browse/book/x?c={bad}")),
                Route::Book {
                    source: "x".into(),
                    chapter: None
                },
                "{bad}"
            );
        }
        assert_eq!(Route::books().href(), "#/books");
        assert_eq!(Route::parse("#/browse/books"), Route::books());
        assert_eq!(Route::parse("#/browse/kind/rule"), Route::books());
        assert_eq!(
            Route::parse("#/browse/book"),
            Route::NotFound("#/browse/book".into())
        );
    }

    #[test]
    fn a_contents_row_is_named_by_identity() {
        let stable = |chapter: &str, anchor: Option<&str>| Route::Book {
            source: "core-rulebook".into(),
            chapter: Some(ContentsRow::Stable {
                chapter: chapter.into(),
                anchor: anchor.map(str::to_string),
            }),
        };
        let row = stable("combat", Some("row-ref-rule-actions--h-full-attack"));
        assert_eq!(
            row.href(),
            "#/browse/book/core-rulebook?c=~combat&a=row-ref-rule-actions--h-full-attack"
        );
        round_trip(row);
        let chapter = stable("combat", None);
        assert_eq!(chapter.href(), "#/browse/book/core-rulebook?c=~combat");
        round_trip(chapter);
        // A chapter id that reads as a position stays an id after the marker.
        let numeric = stable("2", None);
        assert_eq!(numeric.href(), "#/browse/book/core-rulebook?c=~2");
        round_trip(numeric);
        // Characters that a query reserves survive.
        round_trip(stable("a&b/c", Some("row-x y")));
        // A bare marker, or an anchor without a chapter, names no row.
        for bad in ["~", "", "a=row-x"] {
            let Route::Book { chapter, .. } =
                Route::parse(&format!("#/browse/book/core-rulebook?c={bad}"))
            else {
                panic!("a book route");
            };
            assert_eq!(chapter, None, "{bad}");
        }
        let Route::Book { chapter, .. } =
            Route::parse("#/browse/book/core-rulebook?a=row-ref-class-ranger")
        else {
            panic!("a book route");
        };
        assert_eq!(chapter, None);
    }

    #[test]
    fn a_retired_book_id_opens_the_surviving_book() {
        // The corpus once exported the GameMastery Guide under two book ids. The old
        // address keeps opening the one book record.
        assert_eq!(
            Route::parse("#/browse/book/gamemastery-guide"),
            Route::Book {
                source: "game-mastery-guide".into(),
                chapter: None
            }
        );
        assert_eq!(
            Route::parse("#/browse/book/gamemastery-guide?c=7.1"),
            Route::Book {
                source: "game-mastery-guide".into(),
                chapter: Some(ContentsRow::Position(vec![6, 0]))
            }
        );
        assert_eq!(
            Route::parse("#/books/gamemastery-guide/combat"),
            Route::BookChapter {
                source: "game-mastery-guide".into(),
                chapter: "combat".into(),
                anchor: None
            }
        );
        assert_eq!(
            Route::parse("#/browse/source/gamemastery-guide"),
            Route::BrowseSource("game-mastery-guide".into())
        );
        assert_eq!(
            Route::parse("#/entry/ref/rule/getting-started?book=gamemastery-guide"),
            Route::Entry {
                id: EntryId::parse("ref/rule/getting-started").unwrap(),
                anchor: None,
                book: Some("game-mastery-guide".into()),
                chain: None,
                section: None,
                arch: Default::default(),
            }
        );
        // The surviving id and every other book id are unchanged.
        for source in ["game-mastery-guide", "core-rulebook"] {
            assert_eq!(
                Route::parse(&format!("#/browse/book/{source}")),
                Route::Book {
                    source: source.into(),
                    chapter: None
                },
                "{source}"
            );
        }
    }

    #[test]
    fn a_book_filter_of_a_retired_book_id_names_the_book_that_holds_its_entries() {
        // Membership matches the book ids in `source_ids`, so an old link's filter has to carry
        // the current id or it finds nothing.
        assert_eq!(
            Route::parse("#/browse/kind/feat?source=gamemastery-guide"),
            Route::BrowseKind {
                kind: EntryKind::Feat,
                group: None,
                facets: vec![],
                source: Some("game-mastery-guide".into()),
                name: String::new(),
                sort: ListSort::Name,
                stat_blocks: false,
                adds: false,
            }
        );
        assert_eq!(
            Route::parse("#/browse/kind/creature?source=pathfinder-rpg-bestiary"),
            Route::BrowseKind {
                kind: EntryKind::Creature,
                group: None,
                facets: vec![],
                source: Some("bestiary".into()),
                name: String::new(),
                sort: ListSort::Name,
                stat_blocks: false,
                adds: false,
            }
        );
        let Route::Search { sources, .. } = Route::parse("#/search?q=x&source=prpg-core-rulebook")
        else {
            panic!("a search route");
        };
        assert_eq!(sources, ["core-rulebook"]);
        // A current id and a one-off tree (no replacement) pass through unchanged.
        let Route::Search { sources, .. } =
            Route::parse("#/search?q=x&source=core-rulebook&source=pathfinder-comics-3")
        else {
            panic!("a search route");
        };
        assert_eq!(sources, ["core-rulebook", "pathfinder-comics-3"]);
    }

    #[test]
    fn an_address_of_a_deleted_book_tree_opens_its_destination() {
        let book = |source: &str| Route::Book {
            source: source.into(),
            chapter: None,
        };
        // A listing tree opens the printed book. Its chapter and path addresses have no
        // equivalent, so they open the book's page as well.
        for (old, new) in [
            ("prpg-core-rulebook", "core-rulebook"),
            ("pathfinder-rpg-bestiary", "bestiary"),
        ] {
            assert_eq!(Route::parse(&format!("#/browse/book/{old}")), book(new));
            assert_eq!(Route::parse(&format!("#/browse/book/{old}?c=1")), book(new));
            for chapter in ["page-order", "unpaged"] {
                assert_eq!(
                    Route::parse(&format!("#/browse/book/{old}/{chapter}")),
                    book(new),
                    "{old}/{chapter}"
                );
                assert_eq!(
                    Route::parse(&format!("#/books/{old}/{chapter}?a=toc-1")),
                    book(new)
                );
            }
            assert_eq!(
                Route::parse(&format!("#/browse/source/{old}")),
                Route::BrowseSource(new.into())
            );
            assert_eq!(
                Route::parse(&format!("#/entry/ref/rule/getting-started?book={old}")),
                Route::Entry {
                    id: EntryId::parse("ref/rule/getting-started").unwrap(),
                    anchor: None,
                    book: Some(new.into()),
                    chain: None,
                    section: None,
                    arch: Default::default(),
                }
            );
        }
        // A one-off tree has no replacement: its book, chapter and source addresses open Books
        // with a line that says the book was removed.
        for old in ["paizo-blog-sable-company-marine", "pathfinder-comics-3"] {
            let removed = Route::BookRemoved(old.into());
            assert_eq!(Route::parse(&format!("#/browse/book/{old}")), removed);
            assert_eq!(
                Route::parse(&format!("#/browse/book/{old}/page-order")),
                removed
            );
            assert_eq!(
                Route::parse(&format!("#/browse/book/{old}/unpaged")),
                removed
            );
            assert_eq!(Route::parse(&format!("#/browse/source/{old}")), removed);
            round_trip(removed);
        }
    }

    #[test]
    fn a_class_section_is_a_query_and_never_part_of_the_entry_id() {
        let id = EntryId::parse("ref/class/wizard").unwrap();
        let route = Route::Entry {
            id: id.clone(),
            anchor: None,
            book: None,
            chain: None,
            section: Some(Section::Archetypes),
            arch: Default::default(),
        };
        assert_eq!(route.href(), "#/entry/ref/class/wizard?s=archetypes");
        round_trip(route.clone());
        assert_eq!(route.section(), Some(Section::Archetypes));
        // The id, the anchor and the book keep their own places.
        let all = Route::Entry {
            id: id.clone(),
            anchor: Some("arcane-bond".into()),
            book: Some("core-rulebook".into()),
            chain: None,
            section: Some(Section::Spells),
            arch: Default::default(),
        };
        assert_eq!(
            all.href(),
            "#/entry/ref/class/wizard?a=arcane-bond&book=core-rulebook&s=spells"
        );
        round_trip(all);
        // Overview is the page, so it has no value; an unknown or empty value is ignored.
        for hash in [
            "#/entry/ref/class/wizard?s=overview",
            "#/entry/ref/class/wizard?s=",
            "#/entry/ref/class/wizard?s=nope",
            "#/entry/ref/class/wizard",
        ] {
            assert_eq!(Route::parse(hash), Route::entry(id.clone()), "{hash}");
        }
        assert_eq!(
            Route::parse("#/entry/ref/class/wizard?s=FEATURES").section(),
            Some(Section::Features)
        );
        // A prestige class's Requirements stop is a query of the same kind.
        let archer = EntryId::parse("ref/pclass/arcane-archer").unwrap();
        let requirements = Route::Entry {
            id: archer,
            anchor: None,
            book: None,
            chain: None,
            section: Some(Section::Requirements),
            arch: Default::default(),
        };
        assert_eq!(
            requirements.href(),
            "#/entry/ref/pclass/arcane-archer?s=requirements"
        );
        round_trip(requirements);
        // Another route has no section.
        assert_eq!(Route::Home.section(), None);
    }

    #[test]
    fn the_archetype_choices_are_a_query_that_round_trips() {
        let wizard = EntryId::parse("ref/class/wizard").unwrap();
        let physician = EntryId::parse("ref/arc-wizard/arcane-physician").unwrap();
        let route = Route::Entry {
            id: wizard.clone(),
            anchor: None,
            book: None,
            chain: None,
            section: Some(Section::Archetypes),
            arch: ArchFilter {
                keep: vec!["arcane-bond".into(), "scribe-scroll".into()],
                with: Some(physician.clone()),
                ..Default::default()
            },
        };
        assert_eq!(
            route.href(),
            "#/entry/ref/class/wizard?s=archetypes&keep=arcane-bond&keep=scribe-scroll&with=ref%2Farc-wizard%2Farcane-physician"
        );
        round_trip(route.clone());
        assert_eq!(route.arch().keep, ["arcane-bond", "scribe-scroll"]);
        assert_eq!(route.arch().with, Some(physician.clone()));
        // The entry id stays the path (rule 3); the choices ride beside the other parts.
        let all = Route::Entry {
            id: wizard.clone(),
            anchor: Some("arcane-bond".into()),
            book: Some("core-rulebook".into()),
            chain: None,
            section: Some(Section::Archetypes),
            arch: ArchFilter {
                keep: vec!["cantrips".into()],
                with: None,
                ..Default::default()
            },
        };
        assert_eq!(
            all.href(),
            "#/entry/ref/class/wizard?a=arcane-bond&book=core-rulebook&s=archetypes&keep=cantrips"
        );
        round_trip(all);
        // One choice alone.
        let with_only = Route::Entry {
            id: wizard.clone(),
            anchor: None,
            book: None,
            chain: None,
            section: None,
            arch: ArchFilter {
                keep: Vec::new(),
                with: Some(physician),
                ..Default::default()
            },
        };
        round_trip(with_only);
        // Another route has no choices.
        assert!(Route::Home.arch().is_empty());
    }

    #[test]
    fn old_entry_links_parse_with_no_archetype_choices() {
        let wizard = EntryId::parse("ref/class/wizard").unwrap();
        for hash in [
            "#/entry/ref/class/wizard",
            "#/entry/ref/class/wizard?s=archetypes",
            "#/entry/ref/class/wizard?a=arcane-bond",
            "#/entry/ref/class/wizard?a=arcane-bond&book=core-rulebook&s=features",
            "#/entry/ref/pclass/arcane-archer?s=requirements",
        ] {
            let route = Route::parse(hash);
            assert!(route.arch().is_empty(), "{hash}");
            assert_eq!(route.href(), hash, "{hash} serializes back unchanged");
        }
        assert_eq!(
            Route::parse("#/entry/ref/class/wizard?s=archetypes"),
            Route::Entry {
                id: wizard,
                anchor: None,
                book: None,
                chain: None,
                section: Some(Section::Archetypes),
                arch: ArchFilter::default(),
            }
        );
    }

    #[test]
    fn a_bad_archetype_choice_is_dropped_and_a_repeated_one_counts_once() {
        let route = Route::parse(
            "#/entry/ref/class/wizard?keep=arcane-bond&keep=&keep=arcane-bond&keep=cantrips&with=not%20an%20id",
        );
        assert_eq!(route.arch().keep, ["arcane-bond", "cantrips"]);
        assert_eq!(route.arch().with, None);
        // An id that is well formed stays, whether or not the page lists it.
        let route = Route::parse("#/entry/ref/class/wizard?with=ref%2Farc-wizard%2Fgone");
        assert_eq!(
            route.arch().with,
            Some(EntryId::parse("ref/arc-wizard/gone").unwrap())
        );
    }

    #[test]
    fn a_change_of_archetype_choices_alone_is_not_a_navigation_of_the_page() {
        let id = EntryId::parse("ref/class/wizard").unwrap();
        let at = |keep: &[&str], section: Option<Section>, anchor: Option<&str>| Route::Entry {
            id: id.clone(),
            anchor: anchor.map(str::to_owned),
            book: None,
            chain: None,
            section,
            arch: ArchFilter {
                keep: keep.iter().map(|k| k.to_string()).collect(),
                with: None,
                ..Default::default()
            },
        };
        let archetypes = Some(Section::Archetypes);
        assert!(at(&[], archetypes, None).only_arch_differs(&at(&["cantrips"], archetypes, None)));
        assert!(at(&["cantrips"], archetypes, None).only_arch_differs(&at(&[], archetypes, None)));
        // The first choice from a bare address, from another stop, and from an `?a=` address: the
        // list's own links name the Archetypes stop and no anchor.
        assert!(at(&[], None, None).only_arch_differs(&at(&["cantrips"], archetypes, None)));
        assert!(
            at(&[], Some(Section::Features), None).only_arch_differs(&at(
                &["cantrips"],
                archetypes,
                None
            ))
        );
        assert!(at(&[], None, Some("arcane-bond")).only_arch_differs(&at(
            &["cantrips"],
            archetypes,
            None
        )));
        // A class without the stop keeps its section: none stays none.
        assert!(at(&[], None, None).only_arch_differs(&at(&["cantrips"], None, None)));
        // Back from that first choice to the bare address undoes the choice in place too.
        assert!(at(&["cantrips"], archetypes, None).only_arch_differs(&at(&[], None, None)));
        // Leaving the stop for another one with other choices is a move.
        assert!(!at(&["cantrips"], archetypes, None).only_arch_differs(&at(
            &[],
            Some(Section::Features),
            None
        )));
        // Back to an `?a=` address is a move to that heading.
        assert!(!at(&["cantrips"], archetypes, None).only_arch_differs(&at(
            &[],
            None,
            Some("arcane-bond")
        )));
        // The same choices, or a move to another stop, another anchor or another entry, is a
        // different move.
        assert!(!at(&[], archetypes, None).only_arch_differs(&at(&[], archetypes, None)));
        assert!(!at(&[], archetypes, None).only_arch_differs(&at(
            &["cantrips"],
            Some(Section::Features),
            None
        )));
        assert!(!at(&[], None, None).only_arch_differs(&at(
            &["cantrips"],
            archetypes,
            Some("arcane-bond")
        )));
        assert!(!at(&[], None, None).only_arch_differs(&Route::Home));
        let other = Route::entry(EntryId::parse("ref/class/fighter").unwrap());
        assert!(!at(&[], archetypes, None).only_arch_differs(&other));
        // Another book is another page.
        let in_book = Route::Entry {
            id: id.clone(),
            anchor: None,
            book: Some("core-rulebook".into()),
            chain: None,
            section: archetypes,
            arch: ArchFilter {
                keep: vec!["cantrips".into()],
                with: None,
                ..Default::default()
            },
        };
        assert!(!at(&[], archetypes, None).only_arch_differs(&in_book));
    }

    #[test]
    fn a_jump_inside_the_entry_on_screen_is_not_a_navigation() {
        let id = EntryId::parse("ref/class/wizard").unwrap();
        let at = |anchor: Option<&str>, section| Route::Entry {
            id: id.clone(),
            anchor: anchor.map(String::from),
            book: None,
            chain: None,
            section,
            arch: Default::default(),
        };
        assert!(at(None, None).is_section_jump(&at(None, Some(Section::Features))));
        assert!(
            at(None, Some(Section::Spells)).is_section_jump(&at(None, Some(Section::Features)))
        );
        // Back to the plain address from a section is the same kind of move.
        assert!(at(None, Some(Section::Spells)).is_section_jump(&at(None, None)));
        // A stop chosen from an `?a=` address clears the anchor and keeps the page.
        assert!(
            at(Some("arcane-bond"), None).is_section_jump(&at(None, Some(Section::Archetypes)))
        );
        assert!(at(Some("arcane-bond"), None).is_section_jump(&at(None, None)));
        // The same address is no move.
        assert!(!at(None, Some(Section::Spells)).is_section_jump(&at(None, Some(Section::Spells))));
        // A move to an anchor, to another entry, another book or another route is a navigation.
        assert!(!at(None, None).is_section_jump(&at(Some("arcane-bond"), None)));
        assert!(!at(None, Some(Section::Spells)).is_section_jump(&at(Some("arcane-bond"), None)));
        let other = Route::Entry {
            id: EntryId::parse("ref/class/fighter").unwrap(),
            anchor: None,
            book: None,
            chain: None,
            section: Some(Section::Features),
            arch: Default::default(),
        };
        assert!(!at(None, None).is_section_jump(&other));
        let in_book = Route::Entry {
            id: id.clone(),
            anchor: None,
            book: Some("core-rulebook".into()),
            chain: None,
            section: Some(Section::Features),
            arch: Default::default(),
        };
        assert!(!at(None, None).is_section_jump(&in_book));
        assert!(!at(None, None).is_section_jump(&Route::Home));
        assert!(!Route::Home.is_section_jump(&at(None, Some(Section::Features))));
    }

    #[test]
    fn chapter_pages_have_their_own_route_and_accept_the_issue_shape() {
        let route = Route::BookChapter {
            source: "core-rulebook".into(),
            chapter: "combat".into(),
            anchor: None,
        };
        assert_eq!(route.href(), "#/browse/book/core-rulebook/combat");
        round_trip(route.clone());
        // The compact `#/books/<source>/<chapter>` address opens the same page.
        assert_eq!(Route::parse("#/books/core-rulebook/combat"), route);
        // A chapter id with a space or a slash is one encoded segment.
        let odd = Route::BookChapter {
            source: "odd source".into(),
            chapter: "a/b & c".into(),
            anchor: None,
        };
        assert_eq!(odd.href(), "#/browse/book/odd%20source/a%2Fb%20%26%20c");
        round_trip(odd);
        // A section result carries the anchor of its row on the page.
        let section = Route::BookChapter {
            source: "core-rulebook".into(),
            chapter: "combat".into(),
            anchor: Some("toc-3-2".into()),
        };
        assert_eq!(
            section.href(),
            "#/browse/book/core-rulebook/combat?a=toc-3-2"
        );
        round_trip(section.clone());
        assert_eq!(section.anchor().as_deref(), Some("toc-3-2"));
        // A malformed address is not found.
        for hash in ["#/browse/book//combat", "#/books/core-rulebook/%FF"] {
            assert_eq!(Route::parse(hash), Route::NotFound(hash.into()), "{hash}");
        }
    }

    #[test]
    fn a_spell_list_keeps_its_chosen_schools_in_the_url_in_order() {
        let list = Route::SpellList {
            class: "Wizard".into(),
            level: Some(3),
            facets: vec![
                ("school".into(), "evocation".into()),
                ("school".into(), "conjuration".into()),
            ],
            name: String::new(),
        };
        assert_eq!(
            list.href(),
            "#/spells/Wizard/3?school=evocation&school=conjuration"
        );
        round_trip(list);
        round_trip(Route::SpellList {
            class: "Wizard".into(),
            level: None,
            facets: vec![("school".into(), "illusion".into())],
            name: String::new(),
        });
        // Case and repeats do not make a second choice, and an empty value is none.
        assert_eq!(
            Route::parse("#/spells/Wizard?school=Evocation&school=evocation&school="),
            Route::SpellList {
                class: "Wizard".into(),
                level: None,
                facets: vec![("school".into(), "evocation".into())],
                name: String::new(),
            }
        );
    }

    #[test]
    fn a_spell_list_keeps_its_name_filter_after_the_schools() {
        let list = Route::SpellList {
            class: "Wizard".into(),
            level: Some(1),
            facets: vec![("school".into(), "evocation".into())],
            name: "fire ball".into(),
        };
        assert_eq!(
            list.href(),
            "#/spells/Wizard/1?school=evocation&name=fire%20ball"
        );
        round_trip(list);
        let only_name = Route::SpellList {
            class: "Wizard".into(),
            level: None,
            facets: Vec::new(),
            name: "fire".into(),
        };
        assert_eq!(only_name.href(), "#/spells/Wizard?name=fire");
        round_trip(only_name);
        // Characters that mean something in an address survive the round trip, and the name stays
        // one pair of the query.
        for text in ["a&b#c+d é", "x=y", "100%", "  spaced  "] {
            let route = Route::SpellList {
                class: "Wizard".into(),
                level: Some(2),
                facets: vec![("school".into(), "evocation".into())],
                name: text.into(),
            };
            let href = route.href();
            assert!(
                !href[1..].contains(['#', ' ', 'é']),
                "{href} holds a raw character"
            );
            assert_eq!(href.matches('&').count(), 1, "{href}");
            round_trip(route);
        }
        // An empty or blank name is none, and the address drops it.
        for hash in ["#/spells/Wizard?name=", "#/spells/Wizard?name=%20%20"] {
            assert_eq!(
                Route::parse(hash),
                Route::spell_list("Wizard", None),
                "{hash}"
            );
        }
        // Only the first name counts.
        assert_eq!(
            Route::parse("#/spells/Wizard/1?name=a&name=b"),
            Route::SpellList {
                class: "Wizard".into(),
                level: Some(1),
                facets: Vec::new(),
                name: "a".into(),
            }
        );
    }

    #[test]
    fn spell_list_routes_encode_the_class_name() {
        let list = Route::SpellList {
            class: "Elementalist Wizard".into(),
            level: Some(3),
            facets: Vec::new(),
            name: String::new(),
        };
        assert_eq!(list.href(), "#/spells/Elementalist%20Wizard/3");
        round_trip(list);
        let all = Route::SpellList {
            class: "Wizard".into(),
            level: None,
            facets: Vec::new(),
            name: String::new(),
        };
        assert_eq!(all.href(), "#/spells/Wizard");
        round_trip(all);
        round_trip(Route::SpellList {
            class: "Witch".into(),
            level: Some(0),
            facets: Vec::new(),
            name: String::new(),
        });
        for bad in [
            "#/spells/Wizard/x",
            "#/spells/Wizard/-1",
            "#/spells/Wizard/300",
            "#/spells/Wizard/1/2",
            "#/spells//1",
        ] {
            assert_eq!(Route::parse(bad), Route::NotFound(bad.into()), "{bad}");
        }
    }

    #[test]
    fn feat_chains_route_does_not_swallow_other_feat_paths() {
        assert_eq!(Route::parse("#/feats/chains"), Route::feat_chains());
        assert_eq!(Route::parse("#/feats"), Route::NotFound("#/feats".into()));
    }

    #[test]
    fn a_chain_is_an_entry_origin_and_a_book_takes_precedence() {
        let feat = id("ref/feat/cleave");
        let from_chain = Route::entry_from_chain(feat.clone(), id("ref/feat/power-attack"));
        assert_eq!(
            from_chain.href(),
            "#/entry/ref/feat/cleave?chain=ref%2Ffeat%2Fpower-attack"
        );
        assert!(!from_chain.is_section_jump(&Route::entry(feat.clone())));
        assert_eq!(own_address(&from_chain), from_chain);
        round_trip(from_chain);
        assert_eq!(
            Route::parse("#/entry/ref/feat/cleave?chain=ref/feat/power-attack&book=core-rulebook"),
            Route::entry_in_book(feat, "core-rulebook")
        );
    }

    #[test]
    fn empty_and_root_hashes_are_home() {
        for hash in ["", "#", "#/", "/"] {
            assert_eq!(Route::parse(hash), Route::Home, "{hash:?}");
        }
    }

    #[test]
    fn entry_ids_keep_their_slashes() {
        let route = Route::entry(id("core-rulebook/spells/fireball"));
        assert_eq!(route.href(), "#/entry/core-rulebook/spells/fireball");
        round_trip(route);
    }

    #[test]
    fn entry_anchor_is_encoded_in_a_query() {
        let route = Route::Entry {
            id: id("core-rulebook/spells/fireball"),
            anchor: Some("caster level & more/é".into()),
            book: None,
            chain: None,
            section: None,
            arch: Default::default(),
        };
        assert_eq!(
            route.href(),
            "#/entry/core-rulebook/spells/fireball?a=caster%20level%20%26%20more%2F%C3%A9"
        );
        round_trip(route);
    }

    #[test]
    fn an_entry_carries_the_book_it_was_read_from() {
        let route = Route::entry_in_book(id("core-rulebook/spells/fireball"), "core-rulebook");
        assert_eq!(
            route.href(),
            "#/entry/core-rulebook/spells/fireball?book=core-rulebook"
        );
        round_trip(route.clone());
        // The anchor and the book keep each other, in either parameter order.
        let both = Route::Entry {
            id: id("core-rulebook/spells/fireball"),
            anchor: Some("casting".into()),
            book: Some("core-rulebook".into()),
            chain: None,
            section: None,
            arch: Default::default(),
        };
        assert_eq!(
            both.href(),
            "#/entry/core-rulebook/spells/fireball?a=casting&book=core-rulebook"
        );
        round_trip(both);
        assert_eq!(
            Route::parse("#/entry/core-rulebook/spells/fireball?book=core-rulebook&a=casting"),
            Route::Entry {
                id: id("core-rulebook/spells/fireball"),
                anchor: Some("casting".into()),
                book: Some("core-rulebook".into()),
                chain: None,
                section: None,
                arch: Default::default(),
            }
        );
        // An empty context is no context.
        assert_eq!(Route::parse("#/entry/a/b?book="), Route::entry(id("a/b")));
    }

    #[test]
    fn empty_anchor_is_none() {
        assert_eq!(Route::parse("#/entry/a/b?a="), Route::entry(id("a/b")));
    }

    #[test]
    fn malformed_entry_ids_are_not_found() {
        for hash in [
            "#/entry",
            "#/entry/",
            "#/entry//a",
            "#/entry/Bad Id",
            "#/entry/A/b",
            "#/entry/a/-b",
            "#/entry/a%2",
            "#/entry/a/%FF",
        ] {
            assert_eq!(Route::parse(hash), Route::NotFound(hash.into()), "{hash}");
        }
    }

    #[test]
    fn percent_encoded_ids_decode_before_validation() {
        assert_eq!(Route::parse("#/entry/a%2Fb"), Route::entry(id("a/b")));
    }

    #[test]
    fn a_weapon_in_the_address_leaves_the_route_as_it_is() {
        let weapon = id("ref/eq-weapon/longsword");
        let href = attack_weapon_href(&weapon);
        assert_eq!(
            href,
            "#/quick/attack-routine?weapon=ref%2Feq-weapon%2Flongsword"
        );
        assert_eq!(attack_weapon(&href), Some(weapon));
        // What a version without the request makes of it.
        assert_eq!(Route::parse(&href), Route::AttackRoutine);
        for hash in [
            "#/quick/attack-routine",
            "#/quick/attack-routine?weapon=",
            "#/quick/dice?weapon=a",
        ] {
            assert_eq!(attack_weapon(hash), None, "{hash}");
        }
    }

    #[test]
    fn unknown_hashes_are_not_found() {
        for hash in [
            "#/nope",
            "#nope",
            "#/browse/kind/dragon",
            "#/browse/kind",
            "#/search/x",
        ] {
            assert_eq!(Route::parse(hash), Route::NotFound(hash.into()), "{hash}");
        }
        assert_eq!(Route::NotFound("#/nope".into()).href(), "#/nope");
        assert_eq!(Route::NotFound("junk".into()).href(), "#/");
    }

    #[test]
    fn empty_facet_values_are_dropped() {
        // A hand-made URL must not narrow a list on an empty value and show "No  feats".
        let Route::BrowseKind { facets, .. } =
            Route::parse("#/browse/kind/feat?facet=feat_type:&l=b")
        else {
            panic!("not a kind route");
        };
        assert!(facets.is_empty());
        let Route::Search { facets, .. } =
            Route::parse("#/search?q=x&facet=feat_type:&facet=descriptor:%20")
        else {
            panic!("not a search route");
        };
        assert!(facets.is_empty());
        // A real pair next to an empty one survives.
        let Route::Search { facets, .. } =
            Route::parse("#/search?facet=feat_type:&facet=school:evocation")
        else {
            panic!("not a search route");
        };
        assert_eq!(facets, [("school".to_string(), "evocation".to_string())]);
    }

    #[test]
    fn search_round_trips_with_filters() {
        round_trip(Route::search("magic missile"));
        round_trip(Route::Search {
            q: "fire & ice+é".into(),
            kinds: vec![EntryKind::Spell, EntryKind::Feat],
            sources: vec!["core-rulebook".into(), "odd source".into()],
            facets: vec![
                ("school".into(), "evocation".into()),
                ("level".into(), "a:b c".into()),
            ],
            linked: None,
            sections: false,
        });
        round_trip(Route::search(""));
    }

    #[test]
    fn the_open_sections_row_rides_in_the_search_url() {
        let open = Route::Search {
            q: "fire".into(),
            kinds: vec![EntryKind::Spell],
            sources: Vec::new(),
            facets: vec![("school".into(), "evocation".into())],
            linked: None,
            sections: true,
        };
        assert_eq!(
            open.href(),
            "#/search?q=fire&kind=spell&facet=school:evocation&sections=1"
        );
        round_trip(open.clone());
        // Only the value `1` opens the row, and a folded search has no marker.
        let Route::Search { sections, .. } = Route::parse("#/search?q=fire&sections=0") else {
            panic!("not a search route");
        };
        assert!(!sections);
        assert_eq!(Route::search("fire").href(), "#/search?q=fire");
        // An open row with no text is still a distinct route.
        round_trip(Route::Search {
            q: String::new(),
            kinds: Vec::new(),
            sources: Vec::new(),
            facets: Vec::new(),
            linked: None,
            sections: true,
        });
    }

    #[test]
    fn a_search_can_be_limited_to_the_entries_that_refer_to_one() {
        let id = EntryId::parse("ref/feat/craft-wondrous-item").unwrap();
        let route = Route::linked(&id, Way::Mentions, EntryKind::Item, "");
        assert_eq!(
            route.href(),
            "#/search?kind=item&mentions=ref/feat/craft-wondrous-item"
        );
        round_trip(route);
        let route = Route::linked(&id, Way::MentionedIn, EntryKind::Rule, "magic item");
        assert_eq!(
            route.href(),
            "#/search?q=magic%20item&kind=rule&mentioned-in=ref/feat/craft-wondrous-item"
        );
        round_trip(route);
        // An encoded slash reads the same, and so does an id that needs an escape.
        let linked = |hash: &str| match Route::parse(hash) {
            Route::Search { linked, .. } => linked,
            _ => panic!("{hash} is not a search route"),
        };
        let mentions = |id: &str| {
            Some(Linked {
                way: Way::Mentions,
                id: id.into(),
            })
        };
        assert_eq!(
            linked("#/search?mentions=ref%2Frule%2Fa&mentioned-in=ref/rule/b"),
            mentions("ref/rule/a")
        );
        round_trip(Route::Search {
            q: "slippers".into(),
            kinds: Vec::new(),
            sources: Vec::new(),
            facets: Vec::new(),
            linked: mentions("odd id & more"),
            sections: false,
        });
        // A pair without a value still limits the search: the page says that it names no entry.
        assert_eq!(linked("#/search?mentions="), mentions(""));
        // An address without the pair is the search it always was.
        assert_eq!(linked("#/search?q=fire&kind=spell"), None);
    }

    #[test]
    fn a_size_facet_link_reads_in_lower_case() {
        for hash in [
            "#/search?q=dragon&kind=creature&facet=size:Huge",
            "#/search?q=dragon&kind=creature&facet=size:huge",
        ] {
            let Route::Search { facets, .. } = Route::parse(hash) else {
                panic!("{hash} is not a search route");
            };
            assert_eq!(facets, [("size".to_string(), "huge".to_string())], "{hash}");
        }
    }

    #[test]
    fn an_old_school_facet_link_lands_on_the_school() {
        for (hash, school) in [
            (
                "#/search?kind=spell&facet=school:conjuration%20(calling)",
                "conjuration",
            ),
            (
                "#/search?facet=school:enchantment%20(compulsion)",
                "enchantment",
            ),
            ("#/search?facet=school:multiple%20(see%20text)", "multiple"),
            ("#/search?facet=school:evocation", "evocation"),
        ] {
            let Route::Search { facets, .. } = Route::parse(hash) else {
                panic!("{hash} is not a search route");
            };
            assert_eq!(
                facets,
                [("school".to_string(), school.to_string())],
                "{hash}"
            );
        }
        // Other fields keep their values.
        let Route::Search { facets, .. } = Route::parse("#/search?facet=descriptor:a%20(b)") else {
            panic!()
        };
        assert_eq!(facets, [("descriptor".to_string(), "a (b)".to_string())]);
    }

    #[test]
    fn search_without_parameters_has_a_short_href() {
        assert_eq!(Route::search("").href(), "#/search");
        assert_eq!(Route::search("a b").href(), "#/search?q=a%20b");
    }

    #[test]
    fn search_ignores_unknown_parameters_and_kinds() {
        assert_eq!(
            Route::parse("#/search?q=x&zz=1&kind=dragon&kind=spell"),
            Route::Search {
                q: "x".into(),
                kinds: vec![EntryKind::Spell],
                sources: vec![],
                facets: vec![],
                linked: None,
                sections: false,
            }
        );
    }

    #[test]
    fn trailing_slashes_are_tolerated() {
        assert_eq!(Route::parse("#/settings/"), Route::Settings);
        assert_eq!(Route::parse("#/settings/diagnostics/"), Route::Diagnostics);
    }

    #[test]
    fn the_updates_query_lands_on_settings_and_names_the_section() {
        assert_eq!(Route::parse(settings_updates_href()), Route::Settings);
        assert!(wants_updates_section(settings_updates_href()));
        assert!(wants_updates_section("#/settings?section=updates&x=1"));
        for hash in [
            "#/settings",
            "#/legal?section=updates",
            "#/settings?section=library",
            "#/settings?section=updates#later",
        ] {
            assert!(!wants_updates_section(hash), "{hash}");
        }
    }

    #[test]
    fn the_options_section_choices_ride_in_the_entry_address() {
        let rogue = EntryId::parse("ref/class/rogue").unwrap();
        let route = Route::Entry {
            id: rogue.clone(),
            anchor: None,
            book: None,
            chain: None,
            section: Some(Section::Options),
            arch: ArchFilter {
                options: Box::new(OptionChoice {
                    group: Some("rogue-talent".into()),
                    find: "bleed ing".into(),
                    source: Some("core-rulebook".into()),
                    level: Some(2),
                }),
                ..Default::default()
            },
        };
        let href = route.href();
        assert_eq!(
            href,
            "#/entry/ref/class/rogue?s=options&group=rogue-talent&find=bleed%20ing&source=core-rulebook&level=2"
        );
        assert_eq!(Route::parse(&href), route);
        // A bare `s=options` is the class's first group with nothing narrowed.
        let bare = Route::parse("#/entry/ref/class/rogue?s=options");
        assert_eq!(bare.section(), Some(Section::Options));
        assert_eq!(*bare.arch().options, OptionChoice::default());
        assert!(!bare.arch().options.narrows());
        // A blank name and a level that is no number read as nothing.
        let odd = Route::parse("#/entry/ref/class/rogue?s=options&find=&level=x&group=");
        assert_eq!(*odd.arch().options, OptionChoice::default());
    }

    #[test]
    fn a_choice_in_the_options_section_leaves_scroll_alone_but_a_stop_and_back_do_not() {
        let at = |section, group: Option<&str>, find: &str| Route::Entry {
            id: EntryId::parse("ref/class/rogue").unwrap(),
            anchor: None,
            book: None,
            chain: None,
            section,
            arch: ArchFilter {
                options: Box::new(OptionChoice {
                    group: group.map(String::from),
                    find: find.into(),
                    ..Default::default()
                }),
                ..Default::default()
            },
        };
        let options = Some(Section::Options);
        // Another chip, and typed text, on the section that is open.
        assert!(at(options, None, "").only_options_differ(&at(options, Some("a"), "")));
        assert!(at(options, Some("a"), "").only_options_differ(&at(options, Some("a"), "bl")));
        // A chip or typing from an address that names no stop is a choice too; the link under a
        // feature scrolls to the section itself.
        assert!(at(None, None, "").only_options_differ(&at(options, Some("a"), "")));
        assert!(at(None, None, "").only_options_differ(&at(options, None, "bl")));
        // A row of the index keeps the choices: it is a jump. Back from the section returns to
        // where the reader was.
        assert!(!at(None, None, "").only_options_differ(&at(options, None, "")));
        assert!(!at(options, Some("a"), "").only_options_differ(&at(None, None, "")));
        assert!(at(None, None, "").is_section_jump(&at(options, Some("a"), "")));
        // The same address, another entry and an anchor are no such choice.
        assert!(!at(options, Some("a"), "").only_options_differ(&at(options, Some("a"), "")));
        assert!(!at(options, None, "").only_options_differ(&Route::Home));
        // A move that also changes the archetype list's choices is not only a choice here.
        let mut kept = at(options, Some("a"), "");
        if let Route::Entry { arch, .. } = &mut kept {
            arch.keep = vec!["arcane-bond".into()];
        }
        assert!(!at(options, None, "").only_options_differ(&kept));
    }

    #[test]
    fn percent_codec_round_trips_and_rejects_bad_input() {
        let text = "a b/c?d=e&f#g%é";
        assert_eq!(percent_decode(&percent_encode(text)).as_deref(), Some(text));
        assert_eq!(percent_decode("%zz"), None);
        assert_eq!(percent_decode("%4"), None);
        assert_eq!(percent_decode("%FF"), None);
        assert_eq!(percent_decode("a+b").as_deref(), Some("a b"));
    }
}
