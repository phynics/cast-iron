//! The spellbook, and the ways to copy, import and remove the worksheet.

use crate::views::tool::{move_ui, ui, words};
use cast_iron_search::normalize;

use super::forms::Form;
use super::picker::{self, Purpose};
use super::*;
use crate::spellcasting::{MAX_TRANSFER_BYTES, Transfer};

pub(super) fn open_book(page: Page, opener: Opener) {
    page.sheets
        .open(Sheet::new(move || book_sheet(page)), opener);
}

/// The recorded spells, with their level for the class that writes the book.
fn book_sheet(page: Page) -> AnyView {
    let session = page.session;
    let query = RwSignal::new(String::new());
    // 0 is every level, and 1 the cantrips.
    let level = RwSignal::new(0usize);
    let spells = memo(move || {
        let (book, classes) = session
            .with(|sheet| {
                let writers = sheet.classes.iter().filter(|class| class.show_book);
                let lists = writers.map(|class| class.list.clone());
                (sheet.book.clone(), lists.collect::<Vec<_>>())
            })
            .unwrap_or_default();
        page.lists.with(|lists| {
            let spells = book.into_iter().map(|id| {
                let known = page.canonical(&id);
                let level = lists.as_deref().and_then(|lists| {
                    lists::spell_level(lists, &known, classes.iter().map(String::as_str))
                });
                let title = page.title(&id);
                (normalize(&title), title, id, level)
            });
            let mut spells: Vec<_> = spells.collect();
            cast_iron_sort::sort_by(&mut spells, |a, b| a.0.cmp(&b.0));
            spells
        })
    });
    let found = memo(move || {
        let needle = query.with(|query| normalize(query));
        let wanted = level.get().checked_sub(1).map(|level| level as u8);
        spells.with(|spells| {
            let found = spells.iter().filter(|spell| {
                spell.0.contains(&needle) && (wanted.is_none() || spell.3 == wanted)
            });
            found.map(|spell| spell.2.clone()).collect::<Vec<_>>()
        })
    });
    let row = move |id: EntryId| {
        let (title, level) = spells.with_untracked(|spells| {
            let spell = spells.iter().find(|spell| spell.2 == id);
            spell
                .map(|spell| (spell.1.clone(), spell.3))
                .unwrap_or_default()
        });
        let level = level.map(|level| match level {
            0 => "Cantrip".into(),
            _ => ordinal(level),
        });
        let description = own_id();
        let spell = id.clone();
        let effect = derive(move || page.spell_effect(&spell));
        let open = move |event| read_recorded(page, id.clone(), pressed(&event));
        view! {
            <button type="button" class="tool-row" aria-describedby=description on:click=open>
                <span class="tool-row-name">{title}<small id=description.clone() aria-hidden="true">{words(effect)}</small></span>
                <span class="tool-row-value">{level.unwrap_or_default()}</span>
                {icons::chevron_right("tool-row-chevron")}
            </button>
        }
        .into_fresh()
    };
    let count = move || match (found.with(Vec::len), spells.with(Vec::len)) {
        (_, 0) => {
            "Record the spells that your spellbook holds. They come first when you prepare.".into()
        }
        (0, _) => "No matching spells.".into(),
        (count, _) => crate::fmt::pluralize(count, "spell", "spells"),
    };
    let levels = std::iter::once("All".to_string()).chain((0..=9).map(level_name));
    let levels: Vec<_> = levels.enumerate().collect();
    let any = derive(move || spells.with(|spells| !spells.is_empty()));
    let record = move |opener| picker::open(page, Purpose::Book, opener);
    let find = move |event| query.set(event_target_value(&event));
    let body = vec![
        view! {
            <input type="search" class="tool-find" aria-label=move_ui("Find in the spellbook", "Im Zauberbuch suchen") placeholder=move_ui("Find in the spellbook", "Im Zauberbuch suchen")
                autocomplete="off" hidden=move || !any.get() on:input=find />
        }
        .into_fresh(),
        rows(vec![
            when(any, vec![choice(
                ui("Level", "Stufe"),
                derive(move || levels.clone()),
                level.into(),
                on(move |index| level.set(index)),
            )]),
            Row::open(ui("Record spells", "Zauber eintragen"), on(record)).calls(true).view(),
        ]),
        view! { <p class="tool-note" class:sr-only=move || found.with(|found| !found.is_empty()) role="status">{count}</p> }
            .into_fresh(),
        view! {
            <div class="tool-rows">
                <For each=move || found.get() key=|id| id.clone() children=row />
            </div>
        }
        .into_fresh(),
    ];
    (page.sheets).frame(
        words(ui("Spellbook", "Zauberbuch")),
        words(page.of(book_size)),
        body,
        page.sheets.done(),
    )
}

/// `23 spells`
pub(super) fn book_size(sheet: &Worksheet) -> String {
    crate::fmt::pluralize(sheet.book.len(), "spell", "spells")
}

/// The rules of a recorded spell, and the way to take it out of the book.
fn read_recorded(page: Page, id: EntryId, opener: Opener) {
    let sheet = move || {
        let title = page.title(&id);
        let message = format!("Removed {title}");
        let spell = id.clone();
        let remove = move |_| {
            page.sheets.close(Close::Done);
            (page.session).act(message.clone(), Change::Forget(spell.clone()), None);
        };
        let body = vec![
            spell::rules(page, id.clone()),
            rows(vec![
                Row::act(
                    ui("Remove from the spellbook", "Aus dem Zauberbuch entfernen"),
                    on(remove),
                )
                .view(),
                spell::page_link(page, &id),
            ]),
        ];
        (page.sheets).frame(words(title), ().into_any(), body, page.sheets.back())
    };
    page.sheets.open(Sheet::new(sheet), opener);
}

pub(super) fn open_copies(page: Page, opener: Opener) {
    page.sheets
        .open(Sheet::new(move || copies_sheet(page)), opener);
}

fn copies_sheet(page: Page) -> AnyView {
    let session = page.session;
    // The text to copy, once the browser has refused to copy it.
    let refused = RwSignal::new(false);
    let status = RwSignal::new("");
    let text = move || {
        let text = session.with(|sheet| serde_json::to_string(&Transfer::new(sheet.clone())));
        text.and_then(Result::ok).unwrap_or_default()
    };
    let copy = move |_| {
        let data = untrack(text);
        status.set("");
        spawn_local(async move {
            let copied = crate::js::copy_text(&data).await.is_ok();
            refused.try_set(!copied);
            status.try_set(if copied {
                "Worksheet copied"
            } else {
                "Could not copy. Select the text and copy it with your device."
            });
        });
    };
    let shown = live(move || {
        if !refused.get() {
            return ().into_any();
        }
        view! { <textarea class="cast-text" readonly rows="4" aria-label=move_ui("Worksheet", "Zauberbogen") prop:value=text /> }.into_any()
    });
    let any = derive(move || session.with(|_| ()).is_some());
    let restore = move |_| {
        page.sheets.close_all(Close::Done);
        session.restore_previous();
    };
    let reset = move |opener| {
        page.replace(("Remove", "Entfernen"), opener, move || session.reset());
    };
    let previous = derive(move || match session.backup() {
        Some(name) if name.is_empty() => "An empty page".into(),
        name => name.unwrap_or_default(),
    });
    let body = vec![
        view! { <p class="tool-note" role="status">{status}</p> }.into_fresh(),
        shown,
        rows(vec![
            when(any, vec![Row::act(ui("Copy this worksheet", "Zauberbogen kopieren"), on(copy)).view()]),
            import_row(page),
            when(
                derive(move || session.backup().is_some()),
                vec![
                    Row::act(ui("Restore the previous worksheet", "Vorherigen Zauberbogen wiederherstellen"), on(restore))
                        .note(previous)
                        .view(),
                ],
            ),
            when(any, vec![Row::act(ui("Remove this worksheet", "Diesen Zauberbogen entfernen"), on(reset)).view()]),
        ]),
        view! { <p class="tool-note">{words(ui("An import and a removal keep the worksheet that they replace.", "Beim Importieren oder Entfernen bleibt der bisherige Zauberbogen erhalten."))}</p> }
            .into_fresh(),
    ];
    (page.sheets).frame(
        words(ui(
            "Copy, import, reset",
            "Kopieren, importieren, zurücksetzen",
        )),
        ().into_any(),
        body,
        page.sheets.done(),
    )
}

impl Page {
    /// Closes the sheets and does what puts the worksheet away. The device keeps one copy, so this
    /// asks first when an older one would go.
    fn replace(
        self,
        action: (&'static str, &'static str),
        opener: Opener,
        run: impl Fn() + Send + Sync + 'static,
    ) {
        let Some((current, kept)) = self.session.loses() else {
            self.sheets.close_all(Close::Done);
            return run();
        };
        let language = crate::ui_language::use_ui_language();
        let question = derive(move || match language.get() {
            crate::ui_language::UiLanguage::English => format!(
                "This device keeps one previous worksheet. If you go on, it keeps {current} and deletes {kept}."
            ),
            crate::ui_language::UiLanguage::German => format!(
                "Dieses Gerät behält einen vorherigen Zauberbogen. Wenn du fortfährst, bleibt {current} erhalten und {kept} wird gelöscht."
            ),
        });
        let title = ui(
            "Replace the previous worksheet",
            "Vorherigen Zauberbogen ersetzen",
        );
        self.sheets
            .ask(title, question, ui(action.0, action.1), run, opener);
    }
}

pub(super) fn import_row(page: Page) -> AnyView {
    let open = move |opener| page.open_form(ImportForm::default(), opener);
    Row::open(
        ui("Import a worksheet", "Zauberbogen importieren"),
        on(open),
    )
    .view()
}

/// The text of a worksheet to import.
#[derive(Clone, Default)]
pub(super) struct ImportForm {
    open: bool,
    text: String,
    error: &'static str,
}

impl Form for ImportForm {
    fn state(page: Page) -> RwSignal<Self> {
        page.forms.import
    }

    fn view(page: Page) -> AnyView {
        import_form(page)
    }

    fn is_open(&self) -> bool {
        self.open
    }

    fn set_open(&mut self, open: bool) {
        self.open = open;
    }

    fn is_changed(&self) -> bool {
        !self.text.trim().is_empty()
    }

    fn name(&self) -> String {
        "Import".into()
    }

    fn stands(&self, _: Option<&Worksheet>) -> bool {
        true
    }

    fn is_like(&self, _: &Self) -> bool {
        true
    }
}

/// Reads the text and names each spell as this library does.
fn review(page: Page, text: &str) -> Result<Transfer, &'static str> {
    let mut transfer = Transfer::parse(text.trim())?;
    page.library.with_value(|library| {
        transfer.canonicalize_spells(|id| {
            let spell = library.canonical_target(id);
            let kind = library.stub(&spell).map(|stub| stub.kind);
            if kind.is_some_and(|kind| kind != EntryKind::Spell) {
                return Err("A worksheet reference points to an entry that is not a spell.");
            }
            Ok(spell)
        })
    })?;
    Ok(transfer)
}

fn import_form(page: Page) -> AnyView {
    let form = page.forms.import;
    let input = move |event| {
        form.update(|form| {
            form.text = event_target_value(&event);
            form.error = "";
        });
    };
    // What the text holds, before it takes the place of the worksheet.
    let holds = memo(move || {
        page.has_read.track();
        let text = form.with(|form| form.text.clone());
        let sheet = review(page, &text).ok()?.worksheet;
        let levels = sheet.numbers().into_iter().filter(|number| *number > 0);
        Some(format!(
            "{} · {}, {} used",
            sheet.roster_summary(),
            crate::fmt::pluralize(levels.count(), "spell level", "spell levels"),
            slots(sheet.spent()),
        ))
    });
    let save = move |()| {
        let text = form.with_untracked(|form| form.text.clone());
        match untrack(|| review(page, &text)) {
            Ok(transfer) => page.replace(("Import", "Importieren"), None, move || {
                page.giving.set(None);
                page.session.spell.set(None);
                if page.session.with(|_| ()).is_none() {
                    // What the reader began on the first visit gives way too.
                    page.forms.class.set(setup::ClassForm::default());
                }
                page.session.import(transfer.clone());
            }),
            Err(error) => form.update(|form| form.error = error),
        }
    };
    let body = view! {
        <label class="cast-import">{words(ui("Text of the worksheet", "Text des Zauberbogens"))}
            <textarea class="cast-text" spellcheck="false" rows="6" autofocus maxlength=MAX_TRANSFER_BYTES.to_string()
                prop:value=move || form.with(|form| form.text.clone()) on:input=input />
        </label>
        <p class="tool-note" role="status">{move || holds.get()}</p>
        <p class="error" role="alert" hidden=move || form.with(|form| form.error.is_empty())>{move || form.with(|form| form.error)}</p>
        <p class="tool-note" hidden=move || page.session.with(|_| ()).is_none()>{words(ui("Your current worksheet is kept as the previous one.", "Dein aktueller Zauberbogen bleibt als vorheriger Bogen erhalten."))}</p>
    };
    (page.sheets).form(
        words(ui("Import a worksheet", "Zauberbogen importieren")),
        ().into_any(),
        vec![body.into_fresh()],
        on(save),
    )
}
