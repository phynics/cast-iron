use super::{
    icons,
    util::{effect, scroll_nearest},
};
use crate::dice::{Die, LastRolls, POOL_LIMIT, Pool, Roll, roll, uniform_below};
use crate::ui_language::{UiLanguage, use_ui_language};
use crate::views::tool::{move_ui, ui, words};
use leptos::{html, prelude::*, tachys::renderer::Rndr};
use std::time::Duration;
use wasm_bindgen::{JsCast, closure::Closure};
use web_sys::{Element, Event, HtmlElement, KeyboardEvent, MouseEvent, PointerEvent};

const HOLD: Duration = Duration::from_millis(500);
const EVENTS: &[&str] = &[
    "click",
    "contextmenu",
    "keydown",
    "pointerdown",
    "pointermove",
    "pointerout",
    "pointerup",
    "pointercancel",
];

fn browser_roll(pool: Pool) -> Option<Roll> {
    let crypto = window().crypto().ok()?;
    let mut failed = false;
    let result = roll(&pool, &mut |sides| {
        uniform_below(sides, || {
            let mut bytes = [0; 4];
            crypto.get_random_values_with_u8_array(&mut bytes).ok()?;
            Some(u32::from_le_bytes(bytes))
        })
        .unwrap_or_else(|| {
            failed = true;
            0
        })
    });
    // Publish a roll only when every draw succeeded.
    (!failed).then_some(result)
}

fn append(parent: &Element, tag: &str, class: &str) -> Element {
    let element = Rndr::create_element(tag, None);
    element.set_class_name(class);
    let _ = parent.append_child(&element);
    element
}

fn attr(node: &Element, name: &str, value: &str) {
    let _ = node.set_attribute(name, value);
}

fn toggle(node: &Element, name: &str, on: bool) {
    let _ = node.toggle_attribute_with_force(name, on);
}

fn focus(node: &Element) {
    if let Some(element) = node.dyn_ref::<HtmlElement>() {
        let _ = element.focus();
    }
}

struct DieControls {
    die: Die,
    add: Element,
    badge: Element,
    remove: Element,
    term: Element,
}

impl DieControls {
    fn new(die: Die) -> Self {
        let add = Rndr::create_element("button", None);
        add.set_class_name("btn");
        add.set_text_content(Some(die.label()));
        attr(&add, "type", "button");
        attr(&add, "aria-label", die.label());
        attr(&add, "aria-keyshortcuts", "Shift+Enter Shift+Space");
        let badge = append(&add, "span", "dice-count");
        attr(&badge, "aria-hidden", "true");

        let remove = Rndr::create_element("button", None);
        remove.set_class_name("btn");
        let term = append(&remove, "span", "");
        let term_id = format!("dice-term-{}", die.label());
        attr(&remove, "type", "button");
        attr(&remove, "aria-describedby", &term_id);
        attr(&term, "id", &term_id);
        // The mark says that a press takes one die away; the add button below has the same label.
        let _ = remove.append_child(&icons::minus());
        Self {
            die,
            add,
            badge,
            remove,
            term,
        }
    }

    fn sync(&self, count: u8, at_limit: bool) {
        attr(
            &self.add,
            "aria-disabled",
            if at_limit { "true" } else { "false" },
        );
        toggle(&self.remove, "hidden", count == 0);
        toggle(&self.badge, "hidden", count == 0);
        if count > 0 {
            self.badge.set_text_content(Some(&count.to_string()));
            self.term.set_text_content(Some(&self.die.term(count)));
        }
    }
}

struct Press {
    die: Die,
    pointer_id: i32,
    origin: (i32, i32),
    timer: Option<TimeoutHandle>,
    rolled: bool,
}

impl Press {
    fn cancel_timer(&mut self) {
        if let Some(timer) = self.timer.take() {
            timer.clear();
        }
    }
}

struct DicePage {
    pool: Pool,
    controls: [DieControls; Die::DESCENDING.len()],
    result: Element,
    last: LastRolls,
    last_list: Element,
    empty: Element,
    clear: Element,
    roll: Element,
    limit: Element,
    status: Element,
    press: Option<Press>,
    language: ReadSignal<UiLanguage>,
}

impl DicePage {
    fn new(root: &Element, language: ReadSignal<UiLanguage>) -> Self {
        let find = |selector| {
            root.query_selector(selector)
                .expect("Dice selector")
                .expect("Dice control")
        };
        let picker = find(".dice-picker");
        let clear = find(".dice-clear");
        let controls = Die::DESCENDING.map(DieControls::new);
        for control in &controls {
            let _ = picker.prepend_with_node_1(&control.add);
            let _ = clear.before_with_node_1(&control.remove);
        }
        let page = Self {
            pool: Pool::default(),
            controls,
            result: find(".dice-result"),
            last: LastRolls::default(),
            last_list: find(".dice-last ol"),
            empty: find(".dice-none"),
            clear,
            roll: find(".dice-roll"),
            limit: find(".dice-limit"),
            status: find(".dice-status"),
            press: None,
            language,
        };
        page.sync_pool();
        page
    }

    fn sync_pool(&self) {
        let language = self.language.get_untracked();
        let size = self.pool.len();
        for control in &self.controls {
            control.sync(self.pool.count(control.die), size == POOL_LIMIT);
            let die = control.die.label();
            let label = match language {
                UiLanguage::English => format!("Remove {die}"),
                UiLanguage::German => format!("{die} entfernen"),
            };
            attr(&control.remove, "aria-label", &label);
        }
        toggle(&self.empty, "hidden", size > 0);
        toggle(&self.clear, "hidden", size == 0);
        toggle(&self.roll, "disabled", size == 0);
        toggle(&self.limit, "hidden", size < POOL_LIMIT);
    }

    fn show_roll(&mut self, pool: Pool) {
        let outcome = browser_roll(pool);
        // Fresh tiles and a fresh text node also handle a repeat of the same roll.
        self.result.set_text_content(None);
        if let Some(outcome) = &outcome {
            self.fill_result(outcome);
            self.list_roll(outcome);
        } else {
            let message = self.language.get_untracked().text(
                "Couldn't roll the dice.",
                "Die Würfel konnten nicht geworfen werden.",
            );
            append(&self.result, "span", "error").set_text_content(Some(message));
        }
        // Large text or a small screen can have the result out of view when Roll is pressed. Its
        // first line is enough: to show every face would move the page further than needed.
        if let Ok(Some(first)) = self.result.query_selector(".error, .dice-total") {
            scroll_nearest(&first);
        }
    }

    fn fill_result(&self, outcome: &Roll) {
        let body = append(&self.result, "div", "dice-outcome");
        let language = self.language.get_untracked();
        let spoken = match language {
            UiLanguage::English => outcome.announcement(),
            UiLanguage::German => outcome.announcement().replace(", total ", ", Summe "),
        };
        append(&body, "span", "sr-only").set_text_content(Some(&spoken));
        let visual = append(&body, "div", "");
        attr(&visual, "aria-hidden", "true");
        // The pool can change after the roll, so the result names its own dice.
        let expression = outcome.expression();
        let rolled = match language {
            UiLanguage::English => format!("Rolled {expression}"),
            UiLanguage::German => format!("{expression} gewürfelt"),
        };
        append(&visual, "div", "dice-rolled").set_text_content(Some(&rolled));
        append(&visual, "div", "dice-total").set_text_content(Some(&outcome.total.to_string()));
        // The total of a single die is its face.
        if outcome.faces.len() < 2 {
            return;
        }
        let faces = append(&visual, "div", "dice-faces");
        toggle(&faces, "data-many", outcome.faces.len() > 10);
        for &(die, face) in &outcome.faces {
            let tile = append(&faces, "span", "dice-face");
            let _ = tile.append_child(&icons::die(die));
            append(&tile, "span", "").set_text_content(Some(&face.to_string()));
        }
    }

    /// The list is no live region: the result has announced the roll already.
    fn list_roll(&mut self, outcome: &Roll) {
        self.last.push(outcome);
        self.last_list.set_text_content(None);
        for (dice, total) in self.last.iter() {
            let row = append(&self.last_list, "li", "");
            append(&row, "span", "").set_text_content(Some(dice));
            append(&row, "b", "").set_text_content(Some(&total.to_string()));
        }
    }

    fn click(&mut self, button: &Element, event: &Event) {
        if button == &self.roll {
            if self.pool.len() > 0 {
                self.show_roll(self.pool);
            }
            return;
        }
        if button == &self.clear {
            focus(&self.controls[Die::D4 as usize].add);
            self.pool = Pool::default();
        } else if let Some(control) = self
            .controls
            .iter()
            .find(|control| &control.remove == button)
        {
            if self.pool.count(control.die) == 1 {
                focus(&control.add);
            }
            self.pool.remove(control.die);
        } else if let Some(control) = self.controls.iter().find(|control| &control.add == button) {
            // Keyboard and assistive activations have no pointer click count.
            let pointer_click = event
                .dyn_ref::<MouseEvent>()
                .is_some_and(|event| event.detail() > 0);
            if pointer_click
                && self
                    .press
                    .as_ref()
                    .is_some_and(|press| press.die == control.die && press.rolled)
            {
                return;
            }
            self.pool.add(control.die);
        }
        self.sync_pool();
        let status = match (self.language.get_untracked(), self.pool.len()) {
            (UiLanguage::German, 0) => "Würfelpool leer".into(),
            (UiLanguage::German, POOL_LIMIT) => {
                format!("{}. Höchstens {POOL_LIMIT} Würfel", self.pool.expression())
            }
            _ => self.pool.status(),
        };
        self.status.set_text_content(Some(&status));
    }
}

fn handle(page: &mut DicePage, mounted: Mounted, event: &Event) {
    let kind = event.type_();
    if matches!(
        kind.as_str(),
        "pointermove" | "pointerup" | "pointerout" | "pointercancel"
    ) {
        if let Some(pointer) = event.dyn_ref::<PointerEvent>()
            && let Some(press) = &mut page.press
            && pointer.pointer_id() == press.pointer_id
            && (kind != "pointermove"
                || press.origin.0.abs_diff(pointer.client_x()) > 12
                || press.origin.1.abs_diff(pointer.client_y()) > 12)
        {
            press.cancel_timer();
        }
        return;
    }
    let Some(button) = event
        .target()
        .and_then(|target| target.dyn_into::<Element>().ok())
        .and_then(|element| element.closest("button").ok().flatten())
    else {
        return;
    };

    if kind == "click" {
        page.click(&button, event);
        return;
    }
    let Some(die) = page
        .controls
        .iter()
        .find(|control| control.add == button)
        .map(|control| control.die)
    else {
        return;
    };
    match kind.as_str() {
        "contextmenu" => event.prevent_default(),
        "keydown" => {
            if let Some(key) = event.dyn_ref::<KeyboardEvent>()
                && key.shift_key()
                && matches!(key.key().as_str(), "Enter" | " ")
            {
                event.prevent_default();
                if !key.repeat() {
                    page.show_roll(Pool::one(die));
                }
            }
        }
        "pointerdown" => {
            if let Some(pointer) = event.dyn_ref::<PointerEvent>()
                && pointer.is_primary()
                && pointer.button() == 0
            {
                if let Some(mut previous) = page.press.take() {
                    previous.cancel_timer();
                }
                let timer = set_timeout_with_handle(
                    move || {
                        mounted.try_update_value(|current| {
                            if let Some(current) = current
                                && let Some(press) = &mut current.page.press
                            {
                                press.timer = None;
                                press.rolled = true;
                                current.page.show_roll(Pool::one(die));
                            }
                        });
                    },
                    HOLD,
                )
                .ok();
                page.press = Some(Press {
                    die,
                    pointer_id: pointer.pointer_id(),
                    origin: (pointer.client_x(), pointer.client_y()),
                    timer,
                    rolled: false,
                });
            }
        }
        _ => {}
    }
}

// A single instance owns the listeners and the typed pool for the life of the page.
struct MountedDice {
    root: Element,
    listener: Closure<dyn FnMut(Event)>,
    page: DicePage,
}

type Mounted = StoredValue<Option<MountedDice>, LocalStorage>;

impl MountedDice {
    fn new(root: Element, mounted: Mounted, language: ReadSignal<UiLanguage>) -> Self {
        let page = DicePage::new(&root, language);
        let listener = Closure::new(move |event: Event| {
            mounted.try_update_value(|current| {
                if let Some(current) = current {
                    handle(&mut current.page, mounted, &event);
                }
            });
        });
        for &kind in EVENTS {
            let _ = root.add_event_listener_with_callback(kind, listener.as_ref().unchecked_ref());
        }
        Self {
            root,
            listener,
            page,
        }
    }
}

impl Drop for MountedDice {
    fn drop(&mut self) {
        for &kind in EVENTS {
            let _ = self
                .root
                .remove_event_listener_with_callback(kind, self.listener.as_ref().unchecked_ref());
        }
        if let Some(mut press) = self.page.press.take() {
            press.cancel_timer();
        }
    }
}

#[component]
pub fn Dice() -> impl IntoView {
    crate::views::tool::title("Dice", "Würfel");
    let language = use_ui_language();
    let root = NodeRef::<html::Div>::new();
    let mounted = StoredValue::new_local(None::<MountedDice>);
    effect(move || {
        if let Some(root) = root.get() {
            mounted.set_value(Some(MountedDice::new(root.into(), mounted, language)));
        }
    });
    effect(move || {
        language.track();
        mounted.with_value(|mounted| {
            if let Some(mounted) = mounted {
                mounted.page.sync_pool();
            }
        });
    });
    on_cleanup(move || {
        mounted.try_update_value(|page| drop(page.take()));
    });

    view! {
        <div class="wide tool-page dice-page" node_ref=root>
            // Tab goes through the pool, the dice and Roll in this order in every view. The stylesheet
            // moves only the result and the list, which take no focus.
            <div class="dice-view">
                <div class="tool-head">
                    {crate::views::tool::breadcrumb()}
                    <h1>{words(ui("Dice", "Würfel"))}</h1>
                </div>
                // The result takes the height that the inputs leave, so neither the dice of the
                // pool nor those of a roll move Roll away from the reader's finger.
                <div class="tool-result dice-result" role="status" aria-live="polite" aria-atomic="true">
                    // The first roll takes the hint away.
                    <p class="hint">{words(ui("Tap a die to add it, then tap Roll.", "Wähle einen Würfel aus und tippe dann auf „Würfeln“."))}</p>
                </div>
                <div class="dice-pool" role="group" aria-label=move_ui("Dice pool", "Würfelpool")>
                    <span class="hint dice-none">{words(ui("No dice yet", "Noch keine Würfel"))}</span>
                    <button type="button" class="text-btn dice-clear" aria-label=move_ui("Clear pool", "Würfelpool leeren") hidden>
                        {words(ui("Clear", "Leeren"))}
                    </button>
                </div>
                <div class="dice-keys">
                    <p class="hint dice-limit" hidden>{move || match language.get() {
                        UiLanguage::English => format!("{POOL_LIMIT} dice maximum"),
                        UiLanguage::German => format!("Höchstens {POOL_LIMIT} Würfel"),
                    }}</p>
                    <div class="dice-picker" role="group" aria-label=move_ui("Add dice", "Würfel hinzufügen")></div>
                    <button type="button" class="btn btn-primary dice-roll" disabled>{words(ui("Roll", "Würfeln"))}</button>
                </div>
                <section class="dice-last" aria-labelledby="dice-last-title">
                    <h2 id="dice-last-title">{words(ui("Last rolls", "Letzte Würfe"))}</h2>
                    <ol role="list"></ol>
                </section>
            </div>
            <p class="sr-only dice-status" role="status"></p>
        </div>
    }
}
