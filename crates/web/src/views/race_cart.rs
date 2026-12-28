//! The alternate racial traits on a race page (#1104): the list that they are picked from, the race
//! with the picks, and the cart that holds them. What fits together and what the race is with a
//! pick is in [`crate::race_build`]; this file draws it.
//!
//! A race that the facts of the library do not state in full has no [`RacePage`], and its page is
//! as it was. Without a pick the page is the printed one.
//!
//! The picks are saved on the device for each race. A link can carry picks. They replace the
//! reader's own only after an answer.

use std::sync::Arc;

use cast_iron_schema::race::RaceRecord;
use cast_iron_schema::{Block, EntryId, Inline, RuleEntry};
use leptos::prelude::*;
use leptos::task::spawn_local;
use wasm_bindgen::JsCast;

use super::entry_contents::Heading;
use crate::fmt::{count, pluralize};
use crate::focus_guard::{FocusTicket, focus_by_id};
use crate::library::Library;
use crate::page_index::Row;
use crate::picks::{Offer, Picks, name_from_id, offer};
use crate::race_build::{Alternate, Built, Fit, Left as Out, Named, Race};
use crate::race_sections::{self, Layout, Parted, ShownTrait};
use crate::route::{self, ArchFilter, CartChoice, Route, use_route};
use crate::store;
use crate::views::cart::{BAR_ID, Cart, Held, Left, Picked, TITLE_ID, cart};
use crate::views::filter_menu::{
    MenuOption, MenuSpec, MenuState, dismiss_on_change, menu_button, menu_panel,
};
use crate::views::fresh::IntoFresh;
use crate::views::icons;
use crate::views::page_index::{Page, PageIndex};
use crate::views::race_card::{CardName, race_card};
use crate::views::race_traits::TraitTexts;
use crate::views::related::{RACE_PANEL, attached_body, source_title};
use crate::views::rich;
use crate::views::saved_record::Keeper;
use crate::views::tool::{Notice, Opener, button, derive, live, memo, on, pressed, read, words};

/// The saved picks, as the messages name them.
const WHAT: &str = "alternate traits";

/// What a trait stands under that takes no stated trait's place.
const UNSTATED: &str = "Its text says what it replaces";

const REPLACES: MenuSpec = MenuSpec {
    field: "replaces",
    group: "Replaces",
    all_label: "Any trait",
    find_label: "Find a trait",
    list_label: "Replaced trait",
    singular: "trait",
    plural: "traits",
};

/// The picks above the router, and their saved record.
#[derive(Clone, Copy)]
pub(crate) struct Session {
    saved: RwSignal<Picks>,
    keeper: Keeper,
}

impl Session {
    pub(crate) fn provide() {
        let saved = RwSignal::new(Picks::default());
        let take = move |raw: String| {
            saved.set(Picks::parse(&raw)?);
            Ok(())
        };
        let session = Self {
            saved,
            keeper: Keeper::new(
                store::KEY_RACIAL_TRAITS,
                WHAT,
                read(saved, Picks::text),
                Callback::new(take),
            ),
        };
        provide_context(session);
        session.keeper.follow();
    }

    /// Reads the record before the page draws, so that nothing moves when it has. Whether the page
    /// has picks to draw.
    pub(crate) async fn refreshed(
        self,
        library: &Library,
        race: &EntryId,
        link: &[String],
    ) -> bool {
        self.keeper.refreshed().await;
        let picks: Vec<String> = self
            .saved
            .with_untracked(|saved| saved.of(race.as_str()).to_vec());
        // A pick can have an id from before the library renamed it.
        let is_old =
            |id: &String| EntryId::parse(id.as_str()).is_ok_and(|id| library.stub(&id).is_none());
        if picks.iter().chain(link).any(is_old) {
            let _ = library.ensure_aliases().await;
        }
        !picks.is_empty() || !link.is_empty()
    }
}

/// The entries that hold the texts of a race's alternate traits.
pub(crate) fn text_ids(record: &RaceRecord) -> Vec<EntryId> {
    let mut ids = Vec::new();
    for item in &record.alternates {
        let brings = item.gives.iter().flat_map(|gives| &gives.traits);
        for id in item.entry.iter().chain(brings) {
            if !ids.contains(id) {
                ids.push(id.clone());
            }
        }
    }
    ids
}

/// What the page shows of an alternate trait besides the facts.
struct Listing {
    /// `Advanced Race Guide`. A trait that only the race's text has can name none.
    book: Option<String>,
    /// Whether the active books have it.
    is_on: bool,
    /// The key of its heading while it is picked.
    anchor: String,
    /// Its text when it has no entry.
    text: Vec<Block>,
}

struct Data {
    race: Race,
    id: EntryId,
    book: Option<String>,
    title: String,
    listing: Vec<Listing>,
    parted: Parted,
    rows: Vec<Row>,
    /// The key of the printed section that the list stands for.
    old_key: Option<String>,
}

impl Data {
    /// The traits that the reader's books have.
    fn listed(&self) -> impl Iterator<Item = usize> + '_ {
        (0..self.listing.len()).filter(|&at| self.listing[at].is_on)
    }

    /// How many of them replace or change a printed trait.
    fn listed_of(&self, at: usize) -> usize {
        let of = self.race.alternates_of(at);
        of.filter(|&pick| self.listing[pick].is_on).count()
    }

    fn name(&self, pick: usize) -> &str {
        &self.race.alternates[pick].title
    }

    fn names(&self, picks: &[usize]) -> Vec<String> {
        picks
            .iter()
            .map(|&pick| self.name(pick).to_string())
            .collect()
    }

    fn printed(&self, places: &[usize]) -> String {
        let names: Vec<_> = places
            .iter()
            .map(|&at| self.race.printed[at].name.as_str())
            .collect();
        names.join(", ")
    }

    /// `Replaces Weapon Familiarity · Changes Languages`
    fn line(&self, item: &Alternate) -> String {
        let mut parts = Vec::new();
        if !item.replaces.is_empty() {
            parts.push(format!("Replaces {}", self.printed(&item.replaces)));
        }
        if !item.changes.is_empty() {
            parts.push(format!("Changes {}", self.printed(&item.changes)));
        }
        if parts.is_empty() {
            parts.push(UNSTATED.to_string());
        }
        parts.join(" · ")
    }

    /// The name of a standard trait in the address: its heading key without the lead.
    fn slug(&self, at: usize) -> &str {
        let anchor = self.race.printed[at].anchor.as_str();
        anchor.strip_prefix("trait-").unwrap_or(anchor)
    }

    fn at_slug(&self, slug: &str) -> Option<usize> {
        (0..self.race.printed.len()).find(|&at| self.slug(at) == slug)
    }

    fn address(&self, anchor: Option<&str>, race: CartChoice) -> Route {
        Route::Entry {
            id: self.id.clone(),
            anchor: anchor.map(str::to_string),
            book: self.book.clone(),
            chain: None,
            section: None,
            arch: ArchFilter {
                cart: Box::new(race),
                ..Default::default()
            },
        }
    }

    /// The list, narrowed to a standard trait.
    fn list_address(&self, at: usize) -> Route {
        let replaces = Some(self.slug(at).to_string());
        self.address(
            Some(RACE_PANEL),
            CartChoice {
                fits: false,
                replaces,
                picks: Vec::new(),
            },
        )
    }
}

/// A saved pick that does not count now.
#[derive(Debug, Clone, PartialEq)]
struct Resting {
    id: String,
    name: String,
    why: String,
}

/// The saved picks of the race as the library has them.
#[derive(Debug, Clone, Default, PartialEq)]
struct State {
    /// The ones that count, in the order of the picks. They fit together.
    applied: Vec<usize>,
    resting: Vec<Resting>,
}

#[derive(Clone)]
struct Undo {
    text: String,
    before: Vec<String>,
    after: Vec<String>,
}

/// What the button of a list row does.
#[derive(Clone, PartialEq)]
enum Way {
    Add,
    Added,
    /// The names of the picks that go.
    Swap(Vec<String>),
    /// The race does not have this sense for it.
    Never(String),
}

#[derive(Clone, Copy)]
pub(crate) struct RacePage {
    data: StoredValue<Arc<Data>>,
    session: Session,
    state: Memo<State>,
    /// The race as the page shows it.
    built: Memo<Built>,
    /// The picks that the page shows: none while it shows the race as printed.
    shown: Memo<Vec<usize>>,
    as_printed: RwSignal<bool>,
    undo: RwSignal<Option<Undo>>,
    open: RwSignal<bool>,
    /// The picks of a link that wait for an answer.
    offered: RwSignal<Vec<String>>,
    /// The link that was made last, when the browser could not copy it.
    link: RwSignal<Option<(String, bool)>>,
    texts: StoredValue<Option<TraitTexts>, LocalStorage>,
    library: StoredValue<Library, LocalStorage>,
}

/// Whether a click on a link is the reader's plain one, which the page handles itself.
fn is_plain(event: &web_sys::MouseEvent) -> bool {
    event.button() == 0
        && !event.ctrl_key()
        && !event.meta_key()
        && !event.shift_key()
        && !event.alt_key()
}

/// The book that the text of a trait names: `Sources: Inner Sea Races pg 214`.
fn printed_book(text: &[Block]) -> Option<String> {
    let Block::Paragraph { content, .. } = text.first()? else {
        return None;
    };
    let words = rich::plain_text(content);
    let (book, _) = words
        .trim_start()
        .strip_prefix("Sources: ")?
        .split_once(" pg ")?;
    Some(book.to_string())
}

fn trait_body(layout: &Layout, race: &Race) -> (Vec<Block>, Option<String>) {
    // The section that prints the traits of a race without entries becomes the list.
    let titles: Vec<&str> = race
        .alternates
        .iter()
        .filter(|item| item.entry.is_none())
        .map(|item| item.title.as_str())
        .collect();
    match race_sections::take_alternates(&layout.body, &titles) {
        Some((body, key)) => (body, Some(key)),
        None => (layout.body.clone(), None),
    }
}

/// The page and a saved destination need the same keys, including a chosen
/// alternate that is still active after book selections and conflicts are applied.
fn race_data(
    library: &Library,
    entry: &RuleEntry,
    record: &RaceRecord,
    layout: &Layout,
    book: Option<&String>,
) -> Option<(Data, Vec<Heading>)> {
    let race = Race::read(record, &layout.traits)?;
    let discovery = library.discovery();
    let listing: Vec<Listing> = race
        .alternates
        .iter()
        .map(|item| {
            let last = item.id.rsplit('/').next().unwrap_or(&item.id);
            let text = match item.entry {
                Some(_) => Vec::new(),
                None => race_sections::alternate_text(&entry.body, &item.title),
            };
            Listing {
                book: match &item.entry {
                    Some(id) => Some(source_title(library, id)),
                    None => printed_book(&text),
                },
                is_on: (item.entry.as_ref()).is_none_or(|id| discovery.is_eligible(id.as_str())),
                anchor: format!("pick-{last}"),
                text,
            }
        })
        .collect();
    let (body, old_key) = trait_body(layout, &race);
    // The individual traits still have headings after they become interactive rows.
    let headings = super::entry_contents::destinations(&body);
    let total = listing.iter().filter(|item| item.is_on).count();
    let rows = race_sections::index_rows(
        &entry.title,
        &body,
        (total > 0).then_some((total, RACE_PANEL)),
    );
    let parted = race_sections::part(&Layout {
        body,
        traits: layout.traits.clone(),
    });
    let data = Data {
        race,
        id: entry.id.clone(),
        book: book.cloned(),
        title: entry.title.clone(),
        listing,
        parted,
        rows,
        old_key,
    };
    Some((data, headings))
}

fn append_picks(headings: &mut Vec<Heading>, data: &Data, picks: &[usize]) {
    for &pick in picks {
        headings.push(Heading {
            level: 3,
            title: data.name(pick).to_string(),
            anchor: data.listing[pick].anchor.clone(),
        });
    }
}

pub(super) async fn saved_headings(
    library: &Library,
    entry: &RuleEntry,
    record: &RaceRecord,
    layout: &Layout,
    session: Session,
    anchor: &str,
) -> Option<Vec<Heading>> {
    // A printed heading needs neither the choices nor the full interactive list.
    if !anchor.starts_with("pick-") {
        let race = Race::read(record, &layout.traits)?;
        let (body, _) = trait_body(layout, &race);
        return Some(super::entry_contents::destinations(&body));
    }
    let (data, mut headings) = race_data(library, entry, record, layout, None)?;
    if session.refreshed(library, &entry.id, &[]).await {
        let state = session
            .saved
            .with_untracked(|saved| read_state(&data, library, saved.of(entry.id.as_str())));
        append_picks(&mut headings, &data, &state.applied);
    }
    Some(headings)
}

impl RacePage {
    /// The page of a race whose facts are in the library, or `None`: the page then stays as printed.
    pub(crate) fn new(
        library: &Library,
        entry: &RuleEntry,
        record: &RaceRecord,
        layout: &Layout,
        book: Option<&String>,
    ) -> Option<(Self, Vec<Heading>)> {
        let session = use_context::<Session>()?;
        let (data, headings) = race_data(library, entry, record, layout, book)?;
        let data = StoredValue::new(Arc::new(data));
        let library = StoredValue::new_local(library.clone());
        let state = memo(move || {
            let data = data.get_value();
            let saved = session
                .saved
                .with(|saved| saved.of(data.id.as_str()).to_vec());
            library.with_value(|library| read_state(&data, library, &saved))
        });
        let as_printed = RwSignal::new(false);
        let shown = memo(move || match as_printed.get() {
            true => Vec::new(),
            false => state.with(|state| state.applied.clone()),
        });
        let built =
            memo(move || shown.with(|picks| data.with_value(|data| data.race.build(picks))));
        let page = Self {
            data,
            session,
            state,
            built,
            shown,
            as_printed,
            undo: RwSignal::new(None),
            open: RwSignal::new(false),
            offered: RwSignal::new(Vec::new()),
            link: RwSignal::new(None),
            texts: StoredValue::new_local(None),
            library,
        };
        page.follow_link();
        Some((page, headings))
    }

    pub(super) fn append_shown(self, headings: &mut Vec<Heading>) {
        self.shown
            .with(|picks| append_picks(headings, &self.data(), picks));
    }

    fn data(self) -> Arc<Data> {
        self.data.get_value()
    }

    /// The texts of the alternate traits, which can come after the page.
    pub(crate) fn set_texts(self, texts: TraitTexts) {
        self.texts.set_value(Some(texts));
    }

    /// The body without the traits, and the views that draw them in it.
    pub(crate) fn body(self) -> (Vec<Block>, rich::Inserts) {
        let data = self.data();
        let last = data.race.printed.len();
        let inserts = data
            .parted
            .runs
            .iter()
            .map(|(at, range)| {
                let range = range.clone();
                let draw = move |()| {
                    let mut views: Vec<AnyView> =
                        range.clone().map(|at| self.trait_part(at)).collect();
                    if range.end == last {
                        views.push(self.unstated());
                    }
                    views.into_any()
                };
                (*at, Callback::new(draw))
            })
            .collect();
        (data.parted.body.clone(), inserts)
    }

    // ---- the picks --------------------------------------------------------------------------

    fn own(self) -> Vec<String> {
        let data = self.data();
        (self.session.saved).with_untracked(|saved| saved.of(data.id.as_str()).to_vec())
    }

    /// Saves other picks. What the reader looks at stays where it is, and `text` names what a press
    /// took away, with the way back.
    fn save(
        self,
        picks: Vec<String>,
        text: Option<String>,
        pressed: Option<&web_sys::HtmlElement>,
    ) {
        if !untrack(|| self.session.keeper.is_ready()) {
            return;
        }
        let held = Held::take(pressed);
        let ticket = FocusTicket::take();
        let before = self.own();
        self.undo.set(text.map(|text| Undo {
            text,
            before,
            after: picks.clone(),
        }));
        self.link.set(None);
        self.as_printed.set(false);
        let data = self.data();
        (self.session.saved).update(|saved| saved.set(data.id.as_str(), picks));
        held.settle();
        self.keep_focus(ticket);
    }

    /// A control that goes away with the pick leaves its focus to the cart, or to the list.
    fn keep_focus(self, ticket: FocusTicket) {
        if ticket.had_focus() {
            request_animation_frame(move || {
                request_animation_frame(move || {
                    if ticket.has_lost_focus() {
                        let _ = [TITLE_ID, BAR_ID, RACE_PANEL]
                            .iter()
                            .any(|id| focus_by_id(id));
                    }
                });
            });
        }
    }

    /// The saved ids with these picks in front and what rests after them.
    fn ids(self, applied: &[usize], but: &[&str]) -> Vec<String> {
        let data = self.data();
        let picks = applied
            .iter()
            .map(|&pick| data.race.alternates[pick].id.clone());
        let mut ids: Vec<String> = picks.collect();
        self.state.with_untracked(|state| {
            for item in &state.resting {
                if !but.contains(&item.id.as_str()) && !ids.contains(&item.id) {
                    ids.push(item.id.clone());
                }
            }
        });
        ids
    }

    /// Adds a trait, in place of the ones that it does not fit with, or takes it out.
    fn press(self, pick: usize, control: Opener) {
        let data = self.data();
        let applied = self.state.with_untracked(|state| state.applied.clone());
        if applied.contains(&pick) {
            return self.remove(pick, control);
        }
        let out = match data.race.fit(pick, &applied) {
            Fit::Fits => Vec::new(),
            Fit::InPlaceOf(out) => out,
            Fit::Needs(_) => return,
        };
        let mut next = applied;
        next.retain(|other| !out.contains(other));
        next.push(pick);
        let text = (!out.is_empty()).then(|| format!("{} removed", data.names(&out).join(" and ")));
        self.save(self.ids(&next, &[]), text, control.as_ref());
    }

    fn remove(self, pick: usize, control: Opener) {
        let mut next = self.state.with_untracked(|state| state.applied.clone());
        next.retain(|other| *other != pick);
        let text = format!("{} removed", self.data().name(pick));
        self.save(self.ids(&next, &[]), Some(text), control.as_ref());
    }

    fn remove_resting(self, item: &Resting, control: Opener) {
        let applied = self.state.with_untracked(|state| state.applied.clone());
        let next = self.ids(&applied, &[item.id.as_str()]);
        self.save(
            next,
            Some(format!("{} removed", item.name)),
            control.as_ref(),
        );
    }

    fn remove_all(self, control: Opener) {
        let many = pluralize(self.own().len(), "alternate trait", "alternate traits");
        self.save(
            Vec::new(),
            Some(format!("{many} removed")),
            control.as_ref(),
        );
    }

    fn take_back(self, control: Opener) {
        if let Some(undo) = self.undo.get_untracked() {
            self.save(undo.before, None, control.as_ref());
        }
    }

    fn show_printed(self, on: bool, control: Opener) {
        let held = Held::take(control.as_ref());
        let ticket = FocusTicket::take();
        self.as_printed.set(on);
        self.open.set(false);
        held.settle();
        self.keep_focus(ticket);
    }

    /// `Your elf`
    fn your(self) -> String {
        format!("Your {}", self.data().title.to_lowercase())
    }

    // ---- the traits in the text -------------------------------------------------------------

    /// What a plain click on the way to the list does. The address can name the list already, so the
    /// page goes there itself.
    fn go(self, at: usize) -> Callback<web_sys::MouseEvent> {
        on(move |event: web_sys::MouseEvent| {
            if !is_plain(&event) {
                return;
            }
            let target = self.data().list_address(at);
            let here = route::use_route().get_untracked() == target;
            // The phone panel follows a new address after closing its history entry.
            if self.open.get_untracked() && !here {
                return;
            }
            event.prevent_default();
            self.open.set(false);
            if !here {
                route::push(&target);
            }
            request_animation_frame(|| {
                route::scroll_to_anchor_with(RACE_PANEL, true);
            });
        })
    }

    /// `24 alternates ›`
    fn way_to_list(self, at: usize) -> Option<AnyView> {
        let data = self.data();
        let many = data.listed_of(at);
        (many > 0).then(|| {
            let go = self.go(at);
            view! {
                <a class="power-level alt-link" href=data.list_address(at).href() on:click=move |event| go.run(event)>
                    {pluralize(many, "alternate", "alternates")}
                    <span class="sr-only">{format!(" for {}", data.race.printed[at].name)}</span>
                    {icons::chevron_right_large()}
                </a>
            }
            .into_fresh()
        })
    }

    /// One standard trait with what the picks do to it. Only a pick that touches it draws it again.
    fn trait_part(self, at: usize) -> AnyView {
        let place = memo(move || self.built.with(|built| built.places.get(at).cloned()));
        let route = use_route();
        // An address that names a replaced trait shows its text, as long as the page stays.
        let named = Memo::new(move |before: Option<&bool>| {
            before == Some(&true)
                || self.data.with_value(|data| {
                    let anchor = data.race.printed[at].anchor.as_str();
                    route.with(|route| route.anchor().as_deref() == Some(anchor))
                })
        });
        live(move || {
            let data = self.data();
            let place = place.get().unwrap_or_default();
            let anchor = &data.race.printed[at].anchor;
            let (heading, text) = &data.parted.traits[at];
            let tail = if place.replaced {
                None
            } else {
                self.way_to_list(at)
            };
            let mut views = vec![rich::trait_head(anchor, heading, place.replaced, tail)];
            if !place.replaced || named.get() {
                views.extend(rich::blocks(text));
            }
            let elsewhere = place.by.iter().copied();
            let elsewhere = elsewhere.filter(|pick| !place.here.contains(pick) || !place.replaced);
            for pick in elsewhere {
                let replaces = data.race.alternates[pick].replaces.contains(&at);
                let lead = if replaces {
                    "Replaced by "
                } else {
                    "Changed by "
                };
                let href = self.pick_address(pick);
                let name = data.name(pick).to_string();
                views.push(
                    view! { <p class="pick-by">{lead}<a href=href>{name}</a></p> }.into_any(),
                );
            }
            views.extend(place.here.iter().flat_map(|&pick| self.pick_part(pick)));
            views.into_fresh()
        })
    }

    fn unstated(self) -> AnyView {
        let picks = memo(move || self.built.with(|built| built.at_end.clone()));
        live(move || {
            let views: Vec<_> = (picks.get().into_iter())
                .flat_map(|pick| self.pick_part(pick))
                .collect();
            views.into_fresh()
        })
    }

    fn pick_address(self, pick: usize) -> String {
        let data = self.data();
        let anchor = data.listing[pick].anchor.as_str();
        data.address(Some(anchor), CartChoice::default()).href()
    }

    /// The name of a pick with its book, then its text.
    fn pick_part(self, pick: usize) -> Vec<AnyView> {
        let data = self.data();
        let (item, listing) = (&data.race.alternates[pick], &data.listing[pick]);
        let name = match &item.entry {
            Some(entry) => Inline::Link {
                target: entry.clone(),
                anchor: None,
                c: vec![Inline::text(&item.title)],
            },
            None => Inline::text(&item.title),
        };
        let label = format!("Remove {}", item.title);
        let remove = view! {
            <button type="button" class="cart-remove" aria-label=label
                on:click=move |event| self.remove(pick, pressed(&event))>{icons::close()}</button>
        }
        .into_fresh();
        let mut line: Vec<String> = listing.book.iter().cloned().collect();
        if item.is_unstated() {
            line.push(UNSTATED.to_string());
        }
        let mut views = vec![rich::trait_head(
            &listing.anchor,
            &[name],
            false,
            Some(remove),
        )];
        if !line.is_empty() {
            views.push(view! { <p class="pick-by">{line.join(" · ")}</p> }.into_any());
        }
        views.push(self.text(pick));
        views
    }

    /// The text of an alternate trait, its printed condition, and the traits that come with it.
    fn text(self, pick: usize) -> AnyView {
        live(move || {
            let data = self.data();
            let item = &data.race.alternates[pick];
            let mut views: Vec<AnyView> = Vec::new();
            let texts = self.texts.get_value();
            let of = |id: &EntryId| {
                texts.and_then(|texts| {
                    texts.with(|texts| {
                        let found = texts.as_ref()?.iter().find(|(known, _)| known == id)?;
                        Some(rich::blocks(&attached_body(&found.1)))
                    })
                })
            };
            match &item.entry {
                None => views.extend(rich::blocks(&attached_body(&data.listing[pick].text))),
                Some(entry) => match of(entry) {
                    Some(text) => views.extend(text),
                    None => views.push(view! { <p class="hint">"Loading…"</p> }.into_any()),
                },
            }
            if let Some(note) = &item.note {
                views.push(view! { <p class="hint">{note.clone()}</p> }.into_any());
            }
            for id in &item.brings {
                let title = self
                    .library
                    .with_value(|library| library.stub(id).map(|stub| stub.title.clone()));
                if let Some(title) = title {
                    views.push(view! { <p class="pick-brings"><b>{title}</b></p> }.into_any());
                    views.extend(of(id).into_iter().flatten());
                }
            }
            views.into_fresh()
        })
    }

    // ---- the head of the page ---------------------------------------------------------------

    /// The question of a link, the line that says what the page shows, the card, and the cart with
    /// the index.
    pub(crate) fn head(self) -> AnyView {
        let your = self.your().to_lowercase();
        let has_picks = memo(move || self.state.with(|state| !state.applied.is_empty()));
        let mode = live(move || {
            if !has_picks.get() {
                return ().into_any();
            }
            let on = self.as_printed.get();
            let (text, label) = match on {
                true => ("As printed".to_string(), format!("Show {your}")),
                false => {
                    let many = self.shown.with(Vec::len);
                    let many = pluralize(many, "alternate trait", "alternate traits");
                    (format!("With {many}"), "Show as printed".to_string())
                }
            };
            let switch = self::on(move |control| self.show_printed(!on, control));
            view! { <p class="cart-mode"><span>{text}</span>{button("text-btn", label, switch)}</p> }
                .into_fresh()
        });
        let card = live(move || {
            let data = self.data();
            self.built.with(|built| {
                let names = built.names.iter().map(|name| match *name {
                    Named::Standard(at) => CardName {
                        name: data.race.printed[at].name.clone(),
                        anchor: data.race.printed[at].anchor.clone(),
                        chosen: false,
                    },
                    Named::Chosen(pick) => CardName {
                        name: data.name(pick).to_string(),
                        anchor: data.listing[pick].anchor.clone(),
                        chosen: true,
                    },
                });
                let names: Vec<_> = names.collect();
                let card = race_card(
                    &built.summary,
                    &built.score_notes,
                    &names,
                    &data.id,
                    data.book.as_ref(),
                );
                card.map(IntoFresh::into_fresh).into_any()
            })
        });
        let rows = memo(move || {
            let data = self.data();
            self.built.with(|built| rows_with(&data, built))
        });
        let index = live(move || {
            let data = self.data();
            view! { <PageIndex page=Page::Entry { id: data.id.clone(), book: data.book.clone() } rows=rows.get() /> }
                .into_fresh()
        });
        view! {
            {self.question()}
            {mode}
            {card}
            <div class="page-side"><div class="page-side-in">{self.cart()}{index}</div></div>
        }
        .into_fresh()
    }

    fn cart(self) -> AnyView {
        let picked = derive(move || {
            let data = self.data();
            self.state.with(|state| {
                let applied = state.applied.iter().map(|&pick| {
                    let item = &data.race.alternates[pick];
                    Picked {
                        name: item.title.clone(),
                        note: data.line(item),
                        href: Some(self.pick_address(pick)),
                        remove: on(move |control| self.remove(pick, control)),
                    }
                });
                let resting = state.resting.iter().cloned().map(|item| Picked {
                    name: item.name.clone(),
                    note: item.why.clone(),
                    href: None,
                    remove: on(move |control| self.remove_resting(&item, control)),
                });
                applied.chain(resting).collect()
            })
        });
        let left = derive(move || {
            let data = self.data();
            let picks = self.state.with(|state| state.applied.clone());
            let built = data.race.build(&picks);
            (0..data.race.printed.len())
                .filter(|&at| built.places[at].by.is_empty() && data.listed_of(at) > 0)
                .map(|at| Left {
                    name: data.race.printed[at].name.clone(),
                    count: data.listed_of(at),
                    noun: (" alternate", " alternates"),
                    href: data.list_address(at).href(),
                    go: self.go(at),
                })
                .collect()
        });
        let notice = derive(move || {
            let undo = self.undo.get()?;
            let data = self.data();
            let stands = (self.session.saved)
                .with(|saved| saved.of(data.id.as_str()) == undo.after.as_slice());
            stands.then(|| Notice {
                text: undo.text,
                actions: vec![("Undo", on(move |control| self.take_back(control)))],
            })
        });
        let your = self.your().to_lowercase();
        let mode = derive(move || match self.as_printed.get() {
            true => format!("Show {your}"),
            false => "Show as printed".to_string(),
        });
        let copied = derive(move || {
            let copied = matches!(self.link.get(), Some((_, true)));
            if copied { "Link copied" } else { "Copy link" }.to_string()
        });
        let by_hand = live(move || match self.link.get() {
            Some((link, false)) => {
                view! { <pre class="tool-copy" aria-label="Link" tabindex="0">{link}</pre> }
                    .into_any()
            }
            _ => ().into_any(),
        });
        let any = memo(move || self.state.with(|state| !state.applied.is_empty()));
        cart(Cart {
            title: self.your(),
            open: self.open,
            picked,
            count: derive(move || self.state.with(|state| state.applied.len())),
            left_title: "Still standard",
            left,
            notice,
            actions: vec![
                view! {
                    <span hidden=move || !any.get()>
                        {button("text-btn", mode, on(move |control| {
                            self.show_printed(!self.as_printed.get_untracked(), control);
                        }))}
                    </span>
                    <span hidden=move || !any.get()>
                        {button("text-btn", copied, on(move |_| self.copy_link()))}
                    </span>
                }
                .into_fresh(),
                button(
                    "text-btn",
                    "Remove all",
                    on(move |control| self.remove_all(control)),
                ),
                by_hand,
            ],
        })
    }

    // ---- links ------------------------------------------------------------------------------

    fn copy_link(self) {
        let data = self.data();
        let picks = self.state.with_untracked(|state| {
            let ids = state
                .applied
                .iter()
                .map(|&pick| data.race.alternates[pick].id.clone());
            ids.collect()
        });
        let choice = CartChoice {
            fits: false,
            replaces: None,
            picks,
        };
        // The book is the reader's own choice of a printing.
        let mut route = data.address(None, choice);
        if let Route::Entry { book, .. } = &mut route {
            *book = None;
        }
        let hash = route.href();
        let link = format!("{}{hash}", super::share_set::page_address());
        spawn_local(async move {
            let copied = crate::js::copy_text(&link).await.is_ok();
            self.link.try_set(Some((link, copied)));
        });
    }

    /// Reads the picks of the address, now and when a link opens over the page. The reader's own
    /// picks go only after an answer; picks where there were none are taken at once.
    fn follow_link(self) {
        let route = use_route();
        let data = self.data();
        crate::views::util::effect(move || {
            let link = route.with(|route| match route {
                Route::Entry { id, arch, .. } if *id == data.id => arch.cart.picks.clone(),
                _ => Vec::new(),
            });
            if !self.session.keeper.is_ready() {
                return;
            }
            let link: Vec<String> = untrack(|| self.canonical(&link));
            if link.is_empty() {
                self.offered.set(Vec::new());
                return;
            }
            let own = self.canonical(&self.own());
            match offer(&own, &link) {
                Offer::Ask => self.offered.set(link),
                Offer::Same => leave_link_after_arrival(),
                Offer::Take => {
                    self.save(link, None, None);
                    leave_link_after_arrival();
                }
            }
        });
    }

    /// The ids that the library uses now.
    fn canonical(self, ids: &[String]) -> Vec<String> {
        self.library
            .with_value(|library| ids.iter().map(|id| canonical(library, id)).collect())
    }

    fn take_link(self, link: Vec<String>, control: Opener) {
        let text = "Your own traits are replaced".to_string();
        self.save(link, Some(text), control.as_ref());
        self.offered.set(Vec::new());
        leave_link();
    }

    /// Asks before a link replaces the reader's own picks.
    fn question(self) -> AnyView {
        live(move || {
            let link = self.offered.get();
            if link.is_empty() {
                return ().into_any();
            }
            let data = self.data();
            let state = self
                .library
                .with_value(|library| read_state(&data, library, &link));
            let names = |state: &State| {
                let mut names = data.names(&state.applied);
                names.extend(state.resting.iter().map(|item| item.name.clone()));
                names.join(", ")
            };
            let own = self.state.with(|state| names(state));
            let many = pluralize(link.len(), "alternate trait", "alternate traits");
            let take = on(move |control| self.take_link(link.clone(), control));
            let keep = on(move |_| {
                self.offered.set(Vec::new());
                leave_link();
            });
            view! {
                <section class="cart-question" role="group" aria-label="Shared alternate traits">
                    <p><b>{format!("This link has {many}: ")}</b>{names(&state)}</p>
                    <p><b>"You have: "</b>{own}</p>
                    <div class="actions">
                        {button("btn", "Use the link's", take)}
                        {button("btn", "Keep mine", keep)}
                    </div>
                </section>
            }
            .into_fresh()
        })
    }

    // ---- the list ---------------------------------------------------------------------------

    /// All alternate traits of the reader's books, with a menu that narrows them to one standard
    /// trait. A choice hides rows and builds none again, so an open text stays open.
    pub(crate) fn list(self) -> Option<AnyView> {
        let data = self.data();
        let total = data.listed().count();
        if total == 0 {
            return None;
        }
        let route = use_route();
        let replaces = memo(move || {
            let data = self.data();
            let slug = route.with(|route| route.arch().cart.replaces);
            slug.and_then(|slug| data.at_slug(&slug))
                .filter(|&at| data.listed_of(at) > 0)
        });
        let picks = memo(move || self.state.with(|state| state.applied.clone()));
        let rows: Vec<_> = data
            .listed()
            .map(|pick| self.list_row(pick, replaces, picks))
            .collect();
        // The section that the list stands for keeps its address.
        let old = data
            .old_key
            .as_ref()
            .map(|key| view! { <span id=rich::heading_dom_id(key)></span> });
        let delete = on(move |_| {
            self.session.saved.set(Picks::default());
            self.session.keeper.overwrite();
        });
        Some(
            view! {
                <section class="rel alt-list" aria-labelledby=RACE_PANEL>
                    <h2 id=RACE_PANEL tabindex="-1">
                        {old}"Alternate racial traits "<span class="rel-count">{count(total)}</span>
                    </h2>
                    {self.menu(replaces)}
                    {self.session.keeper.problems(RACE_PANEL, delete)}
                    <ul class="alt-rows">{rows}</ul>
                </section>
            }
            .into_fresh(),
        )
    }

    /// The menu of standard traits. A race with one trait to choose for has none.
    fn menu(self, replaces: Memo<Option<usize>>) -> Option<AnyView> {
        let data = self.data();
        let places: Vec<usize> = (0..data.race.printed.len())
            .filter(|&at| data.listed_of(at) > 0)
            .collect();
        if places.len() < 2 {
            return None;
        }
        let menu = MenuState::new();
        let text = derive(move || {
            let data = self.data();
            let name = replaces
                .get()
                .map_or(REPLACES.all_label, |at| data.race.printed[at].name.as_str());
            Some(format!("{}: {name}", REPLACES.group))
        });
        dismiss_on_change(
            menu,
            REPLACES,
            Box::new(move || replaces.get().map(|at| at.to_string())),
        );
        let route = use_route();
        let panel = move || {
            let data = self.data();
            // The address keeps its place on the page.
            let to = |slug: Option<&str>| {
                let mut next = route.get();
                if let Route::Entry { arch, .. } = &mut next {
                    arch.cart.replaces = slug.map(str::to_string);
                }
                next.href()
            };
            let options = places
                .iter()
                .map(|&at| MenuOption {
                    value: data.slug(at).to_string(),
                    label: data.race.printed[at].name.clone(),
                    count: data.listed_of(at) as u32,
                    href: to(Some(data.slug(at))),
                })
                .collect();
            let current = replaces.get().map(|at| data.slug(at).to_string());
            menu_panel(REPLACES, menu, options, current, to(None))
        };
        Some(
            view! {
                <div class="filter-row">
                    {menu_button(REPLACES, menu, text, derive(move || replaces.get().is_some()))}
                </div>
                {panel}
            }
            .into_any(),
        )
    }

    fn list_row(
        self,
        pick: usize,
        replaces: Memo<Option<usize>>,
        picks: Memo<Vec<usize>>,
    ) -> AnyView {
        let data = self.data();
        let (item, listing) = (&data.race.alternates[pick], &data.listing[pick]);
        let touched: Vec<usize> = item.replaces.iter().chain(&item.changes).copied().collect();
        let hidden = move || replaces.get().is_some_and(|at| !touched.contains(&at));
        let way = memo(move || {
            let data = self.data();
            picks.with(|picks| match picks.contains(&pick) {
                true => Way::Added,
                false => match data.race.fit(pick, picks) {
                    Fit::Fits => Way::Add,
                    Fit::InPlaceOf(out) => Way::Swap(data.names(&out)),
                    Fit::Needs(need) => Way::Never(need),
                },
            })
        });
        let mut line = vec![data.line(item)];
        line.extend(listing.book.clone());
        let line = line.join(" · ");
        let place = derive(move || {
            way.with(|way| match way {
                Way::Swap(out) => format!("In place of {}", out.join(" and ")),
                Way::Never(need) => format!("Needs {need}"),
                _ => String::new(),
            })
        });
        let name = item.title.clone();
        let label = move || {
            way.with(|way| match way {
                Way::Added => format!("Added: {name}"),
                Way::Swap(out) => format!("Swap {} for {name}", out.join(" and ")),
                _ => format!("Add {name}"),
            })
        };
        let state = move || {
            way.with(|way| match way {
                Way::Added => "added",
                Way::Swap(_) => "swap",
                _ => "add",
            })
        };
        let word = derive(move || {
            let word = way.with(|way| match way {
                Way::Added => "Added",
                Way::Swap(_) => "Swap",
                _ => "Add",
            });
            word.to_string()
        });
        let never = move || way.with(|way| matches!(way, Way::Never(_)));
        let ready = memo(move || self.session.keeper.is_ready());
        // The text is drawn when the reader first opens the row.
        let opened = RwSignal::new(false);
        let text = live(move || match opened.get() {
            true => self.text(pick),
            false => ().into_any(),
        });
        let page = item.entry.clone().map(|id| {
            let label = format!("{} on its own page", item.title);
            view! { <p><a class="xref" href=Route::entry(id).href()>{label}</a></p> }
        });
        view! {
            <li hidden=hidden>
                <details class="alt-row" data-keep=listing.anchor.clone()
                    on:toggle=move |event| {
                        let open = event.target()
                            .and_then(|target| target.dyn_into::<web_sys::HtmlDetailsElement>().ok())
                            .is_some_and(|details| details.open());
                        if open && !opened.get_untracked() {
                            opened.set(true);
                        }
                    }>
                    <summary>
                        {icons::chevron_right("disclosure-chevron")}
                        <span class="alt-name">
                            <b>{item.title.clone()}</b>
                            <small>{line}</small>
                            <strong>{words(place)}</strong>
                        </span>
                    </summary>
                    <div class="alt-text">{text}{page}</div>
                </details>
                <button type="button" class="btn alt-btn" data-way=state hidden=never
                    disabled=move || !ready.get()
                    aria-label=label aria-pressed=move || way.with(|way| *way == Way::Added).to_string()
                    on:click=move |event| self.press(pick, pressed(&event))>
                    {icons::check()}{words(word)}
                </button>
            </li>
        }
        .into_fresh()
    }
}

/// Takes the picks out of the address. The page stays.
fn leave_link() {
    let mut route = Route::parse(&route::current_hash());
    if let Route::Entry { arch, .. } = &mut route
        && !arch.cart.picks.is_empty()
    {
        arch.cart.picks.clear();
        route::replace(&route);
    }
}

/// [`leave_link`] when the page that the link opened has come to its place: a new address before that
/// would read as a move of the reader, and the page would stay where the one before it was.
fn leave_link_after_arrival() {
    request_animation_frame(|| request_animation_frame(leave_link));
}

fn canonical(library: &Library, id: &str) -> String {
    match EntryId::parse(id) {
        Ok(parsed) => library.canonical_target(&parsed).to_string(),
        Err(_) => id.to_string(),
    }
}

/// The picks that count, and the reason for each that does not. None is dropped.
fn read_state(data: &Data, library: &Library, saved: &[String]) -> State {
    let mut state = State::default();
    let mut known: Vec<(usize, &String)> = Vec::new();
    for id in saved {
        let found = data.race.find(&canonical(library, id));
        let (name, why) = match found {
            Some(pick) if data.listing[pick].is_on => {
                known.push((pick, id));
                continue;
            }
            Some(pick) => {
                let book = data.listing[pick].book.as_deref().unwrap_or("Its book");
                (data.name(pick).to_string(), format!("{book} is turned off"))
            }
            None => (name_from_id(id), "Not in this library".to_string()),
        };
        state.resting.push(Resting {
            id: id.clone(),
            name,
            why,
        });
    }
    let picks: Vec<usize> = known.iter().map(|(pick, _)| *pick).collect();
    let (applied, left) = data.race.settle(&picks);
    state.applied = applied;
    for (pick, out) in left {
        let id = known.iter().find(|(known, _)| *known == pick);
        state.resting.push(Resting {
            id: id.map(|(_, id)| id.to_string()).unwrap_or_default(),
            name: data.name(pick).to_string(),
            why: match out {
                Out::Clash(other) => format!("Doesn't fit with {}", data.name(other)),
                Out::Needs(need) => format!("Needs {need}"),
            },
        });
    }
    state
}

/// The rows of the page's index with the picks.
fn rows_with(data: &Data, built: &Built) -> Vec<Row> {
    let mut shown: Vec<ShownTrait> = (built.places.iter().enumerate())
        .map(|(at, place)| ShownTrait {
            anchor: data.race.printed[at].anchor.clone(),
            replaced: place.replaced,
            alternates: data.listed_of(at),
            chosen: chosen_rows(data, &place.here),
        })
        .collect();
    if let Some(last) = shown.last_mut() {
        last.chosen.extend(chosen_rows(data, &built.at_end));
    }
    race_sections::rows_with_choices(data.rows.clone(), &shown)
}

fn chosen_rows(data: &Data, picks: &[usize]) -> Vec<(String, String)> {
    let row = |&pick: &usize| {
        (
            data.listing[pick].anchor.clone(),
            data.name(pick).to_string(),
        )
    };
    picks.iter().map(row).collect()
}
