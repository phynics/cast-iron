use super::{
    icons,
    util::{effect, scroll_nearest, set_title},
};
use crate::dice::{Die, POOL_LIMIT, POOL_SEPARATOR, Pool, Roll, roll, uniform_below};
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
    term: Element,
    plus: Element,
    remove: Element,
    term_label: Element,
}

impl DieControls {
    fn new(die: Die, pool: &Element) -> Self {
        let add = Rndr::create_element("button", None);
        add.set_class_name("btn");
        add.set_text_content(Some(die.label()));
        attr(&add, "type", "button");
        attr(&add, "aria-label", die.label());
        attr(&add, "aria-keyshortcuts", "Shift+Enter Shift+Space");
        let badge = append(&add, "span", "dice-count");
        attr(&badge, "aria-hidden", "true");

        let term = append(pool, "span", "dice-term");
        let plus = append(&term, "span", "");
        attr(&plus, "aria-hidden", "true");
        plus.set_text_content(Some(POOL_SEPARATOR));
        let remove = append(&term, "button", "btn");
        let term_label = append(&remove, "span", "");
        let term_id = format!("dice-term-{}", die.label());
        attr(&remove, "type", "button");
        attr(&remove, "aria-label", &format!("Remove {}", die.label()));
        attr(&remove, "aria-describedby", &term_id);
        attr(&term_label, "id", &term_id);
        // The mark says that a press takes one die away; the add button below has the same label.
        let _ = remove.append_child(&icons::minus());
        Self {
            die,
            add,
            badge,
            term,
            plus,
            remove,
            term_label,
        }
    }

    fn sync(&self, count: u8, first: bool, at_limit: bool) {
        attr(
            &self.add,
            "aria-disabled",
            if at_limit { "true" } else { "false" },
        );
        toggle(&self.term, "hidden", count == 0);
        toggle(&self.badge, "hidden", count == 0);
        toggle(&self.plus, "hidden", first);
        if count > 0 {
            self.badge.set_text_content(Some(&count.to_string()));
            self.term_label
                .set_text_content(Some(&self.die.term(count)));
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
    clear: Element,
    roll: Element,
    limit: Element,
    status: Element,
    press: Option<Press>,
}

impl DicePage {
    fn new(root: &Element) -> Self {
        let find = |selector| {
            root.query_selector(selector)
                .expect("Dice selector")
                .expect("Dice control")
        };
        let terms = find(".dice-terms");
        let picker = find(".dice-picker");
        let controls = Die::DESCENDING.map(|die| DieControls::new(die, &terms));
        for control in controls.iter().rev() {
            let _ = picker.append_child(&control.add);
        }
        let page = Self {
            pool: Pool::default(),
            controls,
            result: find(".dice-result"),
            clear: find(".dice-clear"),
            roll: find(".dice-roll"),
            limit: find(".dice-limit"),
            status: find(".dice-status"),
            press: None,
        };
        page.sync_pool();
        page
    }

    fn sync_pool(&self) {
        let size = self.pool.len();
        let first = self.pool.groups().next().map(|(die, _)| die);
        for control in &self.controls {
            control.sync(
                self.pool.count(control.die),
                Some(control.die) == first,
                size == POOL_LIMIT,
            );
        }
        toggle(&self.clear, "disabled", size == 0);
        toggle(&self.roll, "disabled", size == 0);
        toggle(&self.limit, "hidden", size < POOL_LIMIT);
    }

    fn show_roll(&self, pool: Pool) {
        let outcome = browser_roll(pool);
        // Fresh tiles and a fresh text node also handle a repeat of the same roll.
        self.result.set_text_content(None);
        self.fill_result(outcome);
        // Large text puts the result below the screen. Its first line is enough: to show every
        // face would move the page, and with it Roll, under the finger of a reader who rolls
        // again.
        if let Ok(Some(first)) = self
            .result
            .query_selector(".error, .dice-total, .dice-face")
        {
            scroll_nearest(&first);
        }
    }

    fn fill_result(&self, outcome: Option<Roll>) {
        let Some(outcome) = outcome else {
            append(&self.result, "span", "error").set_text_content(Some("Couldn't roll the dice."));
            return;
        };
        let body = append(&self.result, "div", "dice-outcome");
        append(&body, "span", "sr-only").set_text_content(Some(&outcome.announcement()));
        let visual = append(&body, "div", "");
        attr(&visual, "aria-hidden", "true");
        // The pool can change after the roll, so the result names its own dice.
        append(&visual, "div", "dice-rolled")
            .set_text_content(Some(&format!("Rolled {}", outcome.expression())));
        if outcome.faces.len() > 1 {
            append(&visual, "div", "dice-total").set_text_content(Some(&outcome.total.to_string()));
        }
        let faces = append(&visual, "div", "dice-faces");
        for (die, face) in outcome.faces {
            let tile = append(&faces, "span", "dice-face");
            let _ = tile.append_child(&icons::die(die));
            append(&tile, "span", "").set_text_content(Some(&face.to_string()));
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
        self.status.set_text_content(Some(&self.pool.status()));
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
    fn new(root: Element, mounted: Mounted) -> Self {
        let page = DicePage::new(&root);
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
    set_title("Dice");
    let root = NodeRef::<html::Div>::new();
    let mounted = StoredValue::new_local(None::<MountedDice>);
    effect(move || {
        if let Some(root) = root.get() {
            mounted.set_value(Some(MountedDice::new(root.into(), mounted)));
        }
    });
    on_cleanup(move || {
        mounted.try_update_value(|page| drop(page.take()));
    });

    view! {
        <div class="dice-page" node_ref=root>
            <h1>"Dice"</h1>
            // The controls come first. The pool line and the result grow with the dice, so
            // nothing above Roll changes its height and Roll stays under the reader's finger.
            <div class="dice-picker" role="group" aria-label="Add dice"></div>
            <button type="button" class="btn btn-primary dice-roll" disabled>"Roll"</button>
            <div class="dice-pool">
                <div class="dice-terms" role="group" aria-label="Dice pool"></div>
                <button type="button" class="btn dice-clear" aria-label="Clear pool" disabled>
                    {icons::close()}
                </button>
            </div>
            <p class="hint dice-limit" hidden>{format!("{POOL_LIMIT} dice maximum")}</p>
            <p class="sr-only dice-status" role="status"></p>
            // The first roll takes the hint away.
            <div class="dice-result" role="status" aria-live="polite" aria-atomic="true">
                <p class="hint">"Tap a die to add it, then tap Roll."</p>
            </div>
        </div>
    }
}
