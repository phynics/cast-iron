import { test, type Page } from "@playwright/test";

// WebKit runs without traces (#1221). Keep events in the page so there are no extra
// Playwright calls between actions, and only send the timeline back on failure.
export async function withFailureTimeline(
  page: Page,
  scenario: "books-undo" | "mixed-party",
  run: () => Promise<void>,
) {
  const finish = await page.evaluateHandle((scenario) => {
    const start = performance.now();
    const events: object[] = [];
    const listeners = new AbortController();
    // Only identify these controls. Never collect arbitrary text, keys or form values.
    const levelField = '.tool-sheet input[type="number"][aria-label^="Level "]';
    const control = (target?: EventTarget | null) => {
      if (!(target instanceof Element)) return null;
      if (target.matches(".preset-row")) return target.getAttribute("aria-label");
      if (target.closest(".undo-line button")) return "Undo";
      if (target.matches("#main, #manage-books-heading, #presets-heading")) return target.id;
      if (target.matches(levelField)) return target.getAttribute("aria-label");
      if (target.closest(".encounter-party button")) return "Party";
      if (target.closest(".tool-sheet-end")) return "Done";
      return target.localName;
    };
    const party = () => {
      const fields = document.querySelectorAll<HTMLInputElement>(levelField);
      const epic = Array.from(document.querySelectorAll(".encounter-budgets button"))
        .find((button) => button.querySelector("span")?.textContent === "Epic");
      return {
        counts: Object.fromEntries(Array.from(fields, (field) => [field.getAttribute("aria-label"), field.value])),
        sheetApl: document.querySelector(".tool-sheet:not([hidden]) .tool-sheet-result")?.textContent,
        party: document.querySelector(".encounter-party > div:not([hidden]) .tool-row-name small")?.textContent,
        apl: document.querySelector(".encounter-party > div:not([hidden]) .tool-row-value")?.textContent,
        epic: epic?.textContent,
      };
    };
    const books = () => ({
      pressed: control(document.querySelector('.preset-row[aria-pressed="true"]')),
      undo: !!document.querySelector(".undo-line button"),
    });
    let previous = "";
    const snapshot = scenario === "books-undo" ? books : party;
    const record = (event: string, source?: Event) => {
      const state = { active: control(document.activeElement), hasFocus: document.hasFocus(), ...snapshot() };
      const current = JSON.stringify(state);
      if (event === "render" && current === previous) return;
      previous = current;
      events.push({
        ms: Math.round(performance.now() - start), event,
        target: control(source?.target),
        related: source instanceof FocusEvent ? control(source.relatedTarget) : undefined,
        ...state,
      });
      if (events.length > 80) events.shift();
    };
    for (const type of ["focusin", "focusout", "keydown", "click", "input", "change"]) {
      document.addEventListener(type, (event) => record(type, event), { capture: true, signal: listeners.signal });
    }
    const observer = new MutationObserver(() => record("render"));
    observer.observe(document.body, {
      subtree: true, childList: true, characterData: true, attributeFilter: ["aria-pressed", "hidden"],
    });
    record("start");
    return (failed: boolean) => {
      listeners.abort();
      observer.disconnect();
      if (failed) {
        record("failure");
        return events;
      }
    };
  }, scenario);
  let failed = true;
  try {
    await run();
    failed = false;
  } finally {
    try {
      const events = await finish.evaluate((stop, failed) => stop(failed), failed);
      if (events) {
        await test.info().attach(`${scenario}.json`, {
          body: JSON.stringify(events, null, 2), contentType: "application/json",
        });
      }
    } catch (error) {
      // A lost page must not replace the original assertion failure.
      if (!failed) throw error;
      console.warn(`Could not attach ${scenario} timeline`);
    } finally {
      await finish.dispose();
    }
  }
}
