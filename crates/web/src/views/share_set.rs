//! Sharing the active books (#408): on Manage books, a row that shows the code for the books
//! that are on now (Copy code, Copy link), a row that takes a code, and the confirmation that every code
//! and every `#/books/manage?set=<code>` link opens. A link made while the section sat on Books
//! (`#/books?set=<code>`) is rewritten to that address by the router. Nothing changes until the reader presses `Use this set`;
//! the write goes through `Library::apply_active_plan`, and Undo restores the earlier set while
//! nothing else has changed it (see `active_books::Recent`).
//!
//! The codec and the plan are pure and native-tested (`book_code`, `book_share`); this file is
//! only the page around them.

use crate::book_code::{self, Shared};
use crate::book_presets;
use crate::book_share::{self, Offer};
use crate::focus_guard::{FocusTicket, Verdict, focus_after_render, focus_by_id};
use crate::library::{Library, use_library};
use crate::route::{self, Route, replace, use_route};
use crate::single_file::{SINGLE_FILE, WEBSITE};
use crate::views::active_books::{PAGE_HEADING, Recent, focus_and_reveal_after_frame, live_recent};
use leptos::prelude::*;
use leptos::task::spawn_local;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

/// The id of the confirmation heading. Focus moves there when a question appears.
const CONFIRM_HEADING: &str = "share-confirm-heading";

/// The id of the status line. An answer takes its button away, and the line can be far below: focus
/// moves there so that the reader sees what happened and where Undo is.
const STATUS: &str = "share-status";

/// Moves focus to the status line.
fn show_status() {
    focus_and_reveal_after_frame(STATUS);
}

/// The history-state field that marks the entry that holds a share link. Back and Forward change
/// the entry without changing the page, so the route alone cannot say that the reader left the
/// entry whose question is on screen: `#/books/manage` is also the address of the entry before it.
/// The mark is a number that is drawn once for the entry and lives only in that entry's history
/// state. An entry that comes after it does not copy it, so a
/// task that finishes later and finds the mark on the entry on screen knows that entry is the one
/// it began on.
const LINK_ENTRY: &str = route::SHARE_LINK_FIELD;

/// A link or a code that the reader answered with `Use this set`, and whose books are saved.
#[derive(Clone)]
struct Answer {
    /// The mark of the entry whose link it was. None for a typed code.
    link: Option<u32>,
    /// The history entry that the reader pressed the button on.
    entry: Option<u32>,
    recent: Recent,
}

/// The answers since the app started. Search is a page of its own, so a save can finish while Manage
/// books is gone: Back to the entry then builds a new page, which must not ask again and which says
/// what was applied.
#[derive(Clone, Copy)]
pub struct Session(RwSignal<Vec<Answer>>);

impl Session {
    pub fn provide() {
        provide_context(Self(RwSignal::new(Vec::new())));
    }

    /// The answer to the link of the entry with this mark.
    fn to_link(self, mark: u32) -> Option<Answer> {
        self.0.with(|answers| {
            answers
                .iter()
                .find(|answer| answer.link == Some(mark))
                .cloned()
        })
    }

    /// What the last answer on this history entry applied.
    fn on_entry(self, entry: Option<u32>) -> Option<Recent> {
        entry?;
        self.0.with_untracked(|answers| {
            let last = answers.iter().rev().find(|answer| answer.entry == entry);
            last.map(|answer| answer.recent.clone())
        })
    }
}

#[derive(Clone)]
struct Panel {
    session: Session,
    library: Library,
    /// The text in the `Enter a code` field.
    entered: RwSignal<String>,
    /// The line under the field when a typed code could not be read. It sits inside the
    /// disclosure, which the reader has open while typing.
    problem: RwSignal<Option<String>>,
    /// An error the reader must see whatever the disclosure's state: a link that did not open a
    /// set, or a write that failed. It sits outside the disclosure.
    notice: RwSignal<Option<String>>,
    /// The code that waits for an answer.
    pending: RwSignal<Option<Shared>>,
    /// What the last change made here did, with its Undo: `Applied Paizo Everything.`, `Now using
    /// 27 books.`, and `Restored your earlier choice.` It lasts while nothing else has changed
    /// the books.
    recent: RwSignal<Option<Recent>>,
    /// The line next to the copy buttons.
    copied: RwSignal<Option<String>>,
    /// Counts the reviews: a new code, a cancel, an answer, and leaving the entry that held the
    /// question each start the next number. A write that finishes late closes the question or
    /// reports its failure only while the number it started under is still the current one, so
    /// it can end the review it answered and no other.
    review_no: Arc<AtomicU64>,
    /// The mark of the history entry whose link opened the question or the error on screen, or
    /// zero (a mark is never zero). The question belongs to that entry: Back leaves it behind.
    link_entry: Arc<AtomicU32>,
    /// The mark of an entry whose link was answered while the reader was on another entry of
    /// this page, so its address still holds the code. It is taken out when the reader is
    /// back on that entry. Zero when there is none.
    settled: Arc<AtomicU32>,
    /// The text that the current review read from the `Enter a code` field (empty for a link).
    /// Ending that review clears the field only while it still holds this text: a code that the
    /// reader pasted meanwhile and has not yet reviewed is theirs.
    reviewed: Arc<Mutex<String>>,
    /// False once the view is gone. A write that finishes after that has no screen to update.
    alive: Arc<AtomicBool>,
}

/// Whether the address on screen still carries a share link's code.
fn address_holds_link() -> bool {
    matches!(Route::parse(&route::current_hash()), Route::BooksSet(_))
}

impl Panel {
    /// Starts the next review and returns its number.
    fn next_review(&self) -> u64 {
        self.review_no.fetch_add(1, Ordering::Relaxed) + 1
    }

    fn current_review(&self) -> u64 {
        self.review_no.load(Ordering::Relaxed)
    }

    /// Reads `text` as a code. A good code waits for an answer; a bad one says why and changes
    /// nothing. Neither touches Undo: the earlier answer stays undoable until another selection
    /// change succeeds. `from_link` puts an error outside the disclosure, which a link's reader
    /// has not opened, and ties the question to the history entry that holds the link.
    fn review(&self, text: &str, from_link: bool) {
        self.next_review();
        self.settled.store(0, Ordering::Relaxed);
        self.notice.set(None);
        // A copy note describes the code that was on screen; a new question makes it stale.
        self.copied.set(None);
        let mark = if from_link {
            route::mark_current_entry(LINK_ENTRY)
        } else {
            0
        };
        self.link_entry.store(mark, Ordering::Relaxed);
        *self
            .reviewed
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = if from_link {
            String::new()
        } else {
            text.to_string()
        };
        match book_code::decode(text) {
            Ok(shared) => {
                self.problem.set(None);
                self.pending.set(Some(shared));
                focus_and_reveal_after_frame(CONFIRM_HEADING);
            }
            Err(error) => {
                self.pending.set(None);
                if from_link {
                    self.problem.set(None);
                    self.notice.set(Some(link_message(error)));
                } else {
                    self.problem.set(Some(error.message()));
                }
            }
        }
    }

    /// The reader moved to another history entry, by Back or Forward: the question and the error
    /// that a link opened belong to the entry that was left. The same entry with a new address
    /// (the rewrite that takes the code out) is not leaving.
    fn left_link_entry(&self) {
        let mark = self.link_entry.load(Ordering::Relaxed);
        if mark == 0 || route::current_entry_mark(LINK_ENTRY) == Some(mark) {
            return;
        }
        self.link_entry.store(0, Ordering::Relaxed);
        self.next_review();
        self.pending.set(None);
        self.notice.set(None);
    }

    /// Back or Forward fired `popstate`. When the reader is back on an entry whose link was
    /// answered meanwhile, the address gets rewritten now; any other move may leave a question.
    fn moved_to_entry(&self) {
        let settled = self.settled.load(Ordering::Relaxed);
        if settled != 0 && route::current_entry_mark(LINK_ENTRY) == Some(settled) {
            self.settled.store(0, Ordering::Relaxed);
            if address_holds_link() {
                replace(&Route::books_manage());
            }
            return;
        }
        self.left_link_entry();
    }

    /// The reader cancelled the question on screen. A write that is still saving it answers
    /// nothing now: its books are saved all the same, and the line for them says so.
    fn cancel(&self) {
        // The question takes its buttons away. The page heading is just above it.
        focus_by_id(PAGE_HEADING);
        self.next_review();
        self.finish(route::current_entry_mark(LINK_ENTRY));
    }

    /// Ends the question, applied or not, and takes its code out of the address so a reload or
    /// Back does not ask again. `asked_on` is the mark of the entry the reader was on when
    /// answering (`None`: an entry that holds no link). The address that gets rewritten is that
    /// entry's, and only while it is the entry on screen: when the reader has since gone
    /// to another entry, that one is not rewritten, and the link's own is
    /// rewritten when the reader comes back to it.
    fn finish(&self, asked_on: Option<u32>) {
        self.link_entry.store(0, Ordering::Relaxed);
        self.pending.set(None);
        if self.entered.get_untracked()
            == *self
                .reviewed
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
        {
            self.entered.set(String::new());
        }
        if !address_holds_link() {
            return;
        }
        if route::current_entry_mark(LINK_ENTRY) == asked_on {
            replace(&Route::books_manage());
        } else if let Some(mark) = asked_on {
            self.settled.store(mark, Ordering::Relaxed);
        }
    }

    fn apply(&self) {
        let Some(shared) = self.pending.get_untracked() else {
            return;
        };
        self.copied.set(None);
        let review = self.current_review();
        let asked_on = route::current_entry_mark(LINK_ENTRY);
        let entry = route::browser_entry();
        let panel = self.clone();
        // The question takes its buttons away. Without a line to show, the page heading above it
        // takes the focus.
        let ticket = FocusTicket::take();
        spawn_local(async move {
            // Worked out inside the write, after any earlier write has landed, as a preset is.
            let library = panel.library.clone();
            let result = library
                .apply_active_plan(|is_active| {
                    book_share::offer(&shared, library.sources(), is_active)
                        .map(|offer| offer.change)
                        .unwrap_or_default()
                })
                .await;
            let applied = match &result {
                Ok(planned) if !planned.change.is_empty() => {
                    Some(Recent::applied(planned, applied_line(&panel.library)))
                }
                _ => None,
            };
            if let Some(recent) = applied.clone() {
                let link = asked_on;
                panel.session.0.update(|answers| {
                    answers.push(Answer {
                        link,
                        entry,
                        recent,
                    });
                });
            }
            // The reader may have left the page while this saved. The books are saved either way;
            // nothing on a page that is gone can be updated.
            if !panel.alive.load(Ordering::Relaxed) {
                return;
            }
            // Whether the question on screen is still the one this write answers. The reader may
            // have reviewed another code, cancelled, or left the entry while it saved.
            let current = panel.current_review() == review;
            let saved = applied.is_some();
            // The books changed, whatever the screen shows now: the line follows the books.
            if saved {
                panel.recent.set(applied);
            }
            match result {
                Ok(_) => {}
                // A failure belongs to its own review: next to another question it would read as
                // that question's failure.
                Err(failure) if current => panel.notice.set(Some(format!(
                    "Could not save the book selection: {failure}"
                ))),
                Err(_) => {}
            }
            if current {
                // Read it first: `finish` can rewrite the address, which ends older tickets.
                let stayed = ticket.verdict() == Verdict::Proceed;
                panel.next_review();
                panel.finish(asked_on);
                if saved {
                    show_status();
                } else if stayed {
                    focus_after_render(PAGE_HEADING.to_string());
                }
            }
        });
    }

    fn undo(&self) {
        let live = live_recent(&self.library, self.recent);
        let Some(recent) = untrack(live) else {
            return;
        };
        let Some(change) = recent.undo_change() else {
            return;
        };
        self.copied.set(None);
        let panel = self.clone();
        spawn_local(async move {
            // Run against the revision that this Undo describes, once every earlier write has
            // landed: a change that was saving when Undo was clicked has since replaced the set,
            // and Undo must not put back books that it chose on purpose.
            let written = panel
                .library
                .apply_active_plan_at(recent.revision(), move |_| change)
                .await;
            if !panel.alive.load(Ordering::Relaxed) {
                return;
            }
            match written {
                Ok(Some(planned)) => {
                    panel.recent.set(Some(Recent::restored(&planned)));
                    show_status();
                }
                // Another change landed first, so this Undo no longer describes the set.
                Ok(None) => {}
                // Nothing changed: the line, and its Undo, stay.
                Err(failure) => panel.notice.set(Some(format!(
                    "Could not save the book selection: {failure}"
                ))),
            }
        });
    }

    fn copy(&self, text: String, done: &'static str) {
        let copied = self.copied;
        copied.set(None);
        spawn_local(async move {
            match crate::js::copy_text(&text).await {
                Ok(()) => copied.set(Some(done.to_string())),
                Err(_) => copied.set(Some(
                    "Could not copy. Press and hold the code to select it.".to_string(),
                )),
            }
        });
    }
}

/// What a bad link says. It names the link's code, then the same advice as a typed code.
fn link_message(error: book_code::CodeError) -> String {
    let advice = error.message();
    match advice.strip_prefix("This code ") {
        Some(rest) => format!("This link's code {rest}"),
        None => format!("This link's code could not be read. {advice}"),
    }
}

/// The status line after a set was applied: the preset it made, else how many books are on.
/// Read from the library after the write, so it describes what the reader now has.
fn applied_line(library: &Library) -> String {
    let books = book_presets::books_of(library.sources());
    match book_presets::matching(&books, |id| library.book_active(id)) {
        Some(preset) => format!("Applied {}.", preset.label()),
        None => {
            let active = library
                .sources()
                .iter()
                .filter(|source| library.book_active(&source.id))
                .count();
            format!(
                "Now using {} {}.",
                crate::fmt::count(active),
                if active == 1 { "book" } else { "books" }
            )
        }
    }
}

/// The address of the page without its hash: where a link to this app starts. The path of a file
/// means nothing to another reader, so a link from there goes to the website.
pub(crate) fn page_address() -> String {
    if SINGLE_FILE {
        return WEBSITE.to_string();
    }
    web_sys::window()
        .and_then(|window| window.location().href().ok())
        .map(|href| href.split('#').next().unwrap_or("").to_string())
        .unwrap_or_default()
}

/// The share section in two places on Manage books: the error and the question go above the
/// `Find a book` field, where a link's question is seen first, and the disclosure with its status
/// line goes after the presets.
pub struct ShareParts {
    pub question: AnyView,
    pub disclosure: AnyView,
}

/// The error and the question, the share disclosure and the status line. They render nothing for
/// a library whose books carry no slots (compiled before #408): such a library cannot name a set.
/// Call it where the page is built: it holds the state of both parts.
pub fn share_parts() -> ShareParts {
    let library = use_library();
    if book_share::slot_map(library.sources()).is_none() {
        return ShareParts {
            question: ().into_any(),
            disclosure: ().into_any(),
        };
    }
    let route = use_route();
    let session = expect_context::<Session>();
    let panel = Panel {
        session,
        library: library.clone(),
        entered: RwSignal::new(String::new()),
        problem: RwSignal::new(None),
        notice: RwSignal::new(None),
        pending: RwSignal::new(None),
        recent: RwSignal::new(session.on_entry(route::browser_entry())),
        copied: RwSignal::new(None),
        review_no: Arc::new(AtomicU64::new(0)),
        link_entry: Arc::new(AtomicU32::new(0)),
        settled: Arc::new(AtomicU32::new(0)),
        reviewed: Arc::new(Mutex::new(String::new())),
        alive: Arc::new(AtomicBool::new(true)),
    };
    let alive = panel.alive.clone();
    on_cleanup(move || alive.store(false, Ordering::Relaxed));

    // A link opens the question. The address keeps the code until the reader answers or types in
    // Find a book. Leaving the link's history entry by Back or Forward takes the question away.
    let linked = panel.clone();
    crate::views::util::effect(move || match route.get() {
        Route::BooksSet(_)
            if route::current_entry_mark(LINK_ENTRY)
                .is_some_and(|mark| untrack(|| session.to_link(mark)).is_some()) =>
        {
            // The reader answered this link, and left the page before the books were saved.
            replace(&Route::books_manage());
        }
        Route::BooksSet(code) => {
            linked.entered.set(String::new());
            linked.review(&code, true);
            if linked.pending.get_untracked().is_none() {
                // A bad link has nothing left to answer; its error stays on the page.
                replace(&Route::books_manage());
            }
        }
        _ => linked.left_link_entry(),
    });
    // The reader is back at the question before the save that answers it has finished. The page that
    // answered it is gone, so this one ends it.
    let late = panel.clone();
    crate::views::util::effect(move || {
        let answered = session.to_link(late.link_entry.load(Ordering::Relaxed));
        if let Some(answer) = answered {
            late.recent.set(Some(answer.recent));
            late.next_review();
            late.finish(answer.link);
        }
    });
    // Back or Forward between two entries with the same address (a link answered or rejected
    // there, and the entry before it) fires `popstate` and
    // no `hashchange`: the route does not change, so the effect above cannot see it.
    let popped = panel.clone();
    let history = window_event_listener(leptos::ev::popstate, move |_| popped.moved_to_entry());
    on_cleanup(move || history.remove());

    let revision = library.selection_revision();
    let code_library = library.clone();
    let code = Memo::new(move |_| {
        revision.get();
        book_share::code_for(code_library.sources(), |id| code_library.book_active(id))
    });
    let offer_library = library.clone();
    let offer = {
        let pending = panel.pending;
        move || -> Option<Offer> {
            revision.get();
            let shared = pending.get()?;
            book_share::offer(&shared, offer_library.sources(), |id| {
                offer_library.book_active(id)
            })
        }
    };

    let question = {
        let panel = panel.clone();
        move || {
            let offer = offer()?;
            let apply = panel.clone();
            let cancel = panel.clone();
            let empty = offer.is_empty();
            let skipped = offer.skipped_line();
            Some(view! {
                <section class="share-confirm" aria-labelledby=CONFIRM_HEADING>
                    <h2 id=CONFIRM_HEADING class="sub-head" tabindex="-1">
                        {if empty { "Same books" } else { "Use this set of books?" }}
                    </h2>
                    <p class="share-summary" data-testid="share-summary">{offer.summary()}</p>
                    <p class="muted share-result" data-testid="share-result">
                        {format!("Afterwards: {}", offer.result_line())}
                    </p>
                    {skipped.map(|line| view! {
                        <p class="muted share-skipped" data-testid="share-skipped">{line}</p>
                    })}
                    <div class="share-actions">
                        {(!empty).then(|| view! {
                            <button type="button" class="btn btn-primary"
                                on:click=move |_| apply.apply()>"Use this set"</button>
                        })}
                        <button type="button" class="btn"
                            on:click=move |_| cancel.cancel()>
                            {if empty { "Close" } else { "Cancel" }}
                        </button>
                    </div>
                </section>
            })
        }
    };

    let copy_code = panel.clone();
    let copy_link = panel.clone();
    let submit = panel.clone();
    let typed = panel.clone();
    let value = panel.clone();
    let undo_panel = panel.clone();
    let live = live_recent(&library, panel.recent);
    let live_text = live.clone();
    let live_class = live.clone();
    let problem = panel.problem;
    let notice = panel.notice;
    let copied = panel.copied;
    let question = view! {
        {move || notice.get().map(|message| view! {
            <p class="error share-notice" role="alert" data-testid="share-notice">{message}</p>
        })}
        {question}
    }
    .into_any();
    let disclosure = view! {
        <div class="tool-rows share-set">
        <details class="share-give">
            <summary class="tool-row">"Share these books"</summary>
            <div class="share-body">
                <p class="share-code-line">
                    <code class="share-code" data-testid="share-code">{move || code.get()}</code>
                </p>
                <div class="share-actions">
                    <button type="button" class="btn" on:click=move |_| {
                        if let Some(text) = code.get_untracked() {
                            copy_code.copy(text, "Copied the code.");
                        }
                    }>"Copy code"</button>
                    <button type="button" class="btn" on:click=move |_| {
                        if let Some(text) = code.get_untracked() {
                            let link = format!("{}{}", page_address(), Route::BooksSet(text).href());
                            copy_link.copy(link, "Copied the link.");
                        }
                    }>"Copy link"</button>
                </div>
                <p class="muted share-note" role="status">{move || copied.get()}</p>
            </div>
        </details>
        <details class="share-take">
            <summary class="tool-row">"Enter a code"</summary>
            <div class="share-body">
                <form class="share-form" on:submit=move |event| {
                    event.prevent_default();
                    let text = submit.entered.get_untracked();
                    submit.review(&text, false);
                }>
                    <label class="sr-only" for="share-entry">"Enter a code"</label>
                    <div class="share-entry">
                        <input id="share-entry" type="text" autocomplete="off" autocapitalize="characters"
                            spellcheck="false"
                            prop:value=move || value.entered.get()
                            on:input=move |event| {
                                let input = event_target::<web_sys::HtmlInputElement>(&event);
                                typed.entered.set(input.value());
                                typed.problem.set(None);
                            } />
                        <button type="submit" class="btn">"Review"</button>
                    </div>
                    {move || problem.get().map(|message| view! {
                        <p class="error" role="alert" data-testid="share-problem">{message}</p>
                    })}
                </form>
            </div>
        </details>
        </div>
        <div class="undo-line share-status" id=STATUS tabindex="-1" role="status" class:has-status=move || live_class().is_some()>
            {move || live_text().map(|recent| recent.text)}
            {move || live().is_some_and(|recent| recent.has_undo()).then(|| {
                let panel = undo_panel.clone();
                view! { <button type="button" class="text-btn" on:click=move |_| panel.undo()>"Undo"</button> }
            })}
        </div>
    }
    .into_any();
    ShareParts {
        question,
        disclosure,
    }
}
