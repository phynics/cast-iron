// The only JavaScript that the app owns besides sw.js. It wraps browser callbacks
// as promises and holds service worker glue. Rust owns every decision.

/** Opens an IndexedDB database. `onUpgrade(db, oldVersion, transaction)` runs in the upgrade transaction. */
export function idbOpen(name, version, onUpgrade) {
  return new Promise((resolve, reject) => {
    const request = indexedDB.open(name, version);
    request.onupgradeneeded = (event) => {
      try {
        onUpgrade(request.result, event.oldVersion, request.transaction);
      } catch (error) {
        request.transaction.abort();
        reject(error);
      }
    };
    request.onsuccess = () => resolve(request.result);
    request.onerror = () => reject(request.error);
  });
}

/** Resolves with the result of an IDBRequest. */
export function idbRequest(request) {
  return new Promise((resolve, reject) => {
    request.onsuccess = () => resolve(request.result);
    request.onerror = () => reject(request.error);
  });
}

/**
 * Resolves when the transaction commits and rejects when it aborts or fails. Rust creates this
 * promise before the first request, so a request that fails first can return before anyone
 * awaits it. The no-op `catch` marks the outcome as observed: such a return reports the failure
 * from the request, and the promise must not also leave an unhandled rejection (a page error).
 * A caller that awaits the promise still gets the rejection.
 */
export function idbTxDone(transaction) {
  const done = new Promise((resolve, reject) => {
    transaction.oncomplete = () => resolve();
    // A request's error event reaches the transaction before the abort, while `transaction.error`
    // is still null (after `abort()` it stays null): take the reason from the request.
    transaction.onerror = (event) =>
      reject(transaction.error || event.target?.error || new Error("transaction failed"));
    transaction.onabort = () => reject(transaction.error || new Error("transaction aborted"));
  });
  done.catch(() => {});
  return done;
}

/** Lowercase hex SHA-256 of a Uint8Array. */
export async function sha256Hex(bytes) {
  const digest = await crypto.subtle.digest("SHA-256", bytes);
  return Array.from(new Uint8Array(digest), (b) => b.toString(16).padStart(2, "0")).join("");
}

/** True when the browser can gunzip a stream (Safari 16.4, Chrome 80, Firefox 113). */
export function gunzipSupported() {
  return typeof DecompressionStream === "function";
}

/**
 * Fetches `url` past the HTTP cache and streams the body, so that Rust can see whether bytes are
 * still arriving. `onProgress(length)` runs when the response starts and after every chunk, with
 * the bytes received so far. Rust owns `controller` and aborts it when no bytes arrive (the stall timeout of the installer).
 * Resolves the body as a Uint8Array, or the HTTP status as a number when the answer is not ok.
 */
export async function fetchBytes(url, controller, onProgress) {
  const signal = controller.signal;
  // Rust drops `onProgress` once it aborts: never call it after that.
  const progress = () => {
    if (!signal.aborted) onProgress(length);
  };
  let length = 0;
  const response = await fetch(url, { cache: "no-store", signal });
  if (!response.ok) {
    response.body?.cancel().catch(() => {});
    return response.status;
  }
  progress();
  if (!response.body) return new Uint8Array(await response.arrayBuffer());
  const reader = response.body.getReader();
  const chunks = [];
  try {
    for (;;) {
      const { done, value } = await reader.read();
      if (done) break;
      chunks.push(value);
      length += value.length;
      progress();
    }
  } finally {
    // Both the end of the body and an abort release the lock.
    reader.releaseLock();
  }
  const bytes = new Uint8Array(length);
  let at = 0;
  for (const chunk of chunks) {
    bytes.set(chunk, at);
    at += chunk.length;
  }
  return bytes;
}

/**
 * Reads a stored gzip file from the cache and decodes it. Resolves the decoded bytes as an
 * ArrayBuffer, or null when the cache has no such file.
 */
export async function cacheReadGunzip(cache, url) {
  const response = await cache.match(url);
  if (!response) return null;
  return new Response(response.body.pipeThrough(new DecompressionStream("gzip"))).arrayBuffer();
}

/** How much of a stored file `cacheGunzipReader` gives to the decoder at once. */
const GZIP_PIECE_BYTES = 64 * 1024;

/**
 * The same file as a reader, for a file too large to hold twice. WebKit gives a stored file as one
 * piece and decodes each piece in one go, so the file is cut into small pieces first.
 */
export async function cacheGunzipReader(cache, url) {
  const response = await cache.match(url);
  if (!response) return null;
  const cut = new TransformStream({
    transform(piece, out) {
      for (let at = 0; at < piece.length; at += GZIP_PIECE_BYTES) {
        out.enqueue(piece.subarray(at, at + GZIP_PIECE_BYTES));
      }
    },
  });
  return response.body.pipeThrough(cut).pipeThrough(new DecompressionStream("gzip")).getReader();
}

/** The next piece as a Uint8Array, or null at the end. Rejects when the file is damaged. */
export async function readPiece(reader) {
  const { done, value } = await reader.read();
  return done ? null : value;
}

// A link stays useful when the platform has no share sheet. Keep Copy available independently.
export function canShareLink(url) {
  return typeof navigator.share === "function" && (navigator.canShare?.({ url }) ?? true);
}

export async function shareLink(url) {
  try {
    await navigator.share({ url });
  } catch (error) {
    if (error?.name !== "AbortError") throw error;
  }
}

// ---- One download at a time ----------------------------------------------------------------
// The tabs of one browser share the library's cache, so only one of them may download into it.
// The browser gives the lock back when its tab closes or crashes.

const INSTALL_LOCK = "cast-iron-install";

/**
 * Gives a text to the reader as a file. With `share` it opens the share sheet, where that takes a
 * file: a download can do nothing in an iPhone app on the Home Screen. Resolves "shared", "stopped"
 * when the reader closed the sheet, or "saved" for a download, of which the page hears no more.
 */
export async function saveFile(name, text, share) {
  const file = new File([text], name, { type: "application/json" });
  if (share && navigator.canShare?.({ files: [file] })) {
    try {
      await navigator.share({ files: [file] });
      return "shared";
    } catch (error) {
      if (error?.name === "AbortError") return "stopped";
    }
  }
  const link = document.createElement("a");
  link.href = URL.createObjectURL(file);
  link.download = name;
  link.click();
  // The browser can still be reading it after the click.
  setTimeout(() => URL.revokeObjectURL(link.href), 60_000);
  return "saved";
}

/**
 * Takes the install lock for this tab. Resolves the function that gives it back, null when
 * another tab holds it, or undefined when the browser has no Web Locks or refuses them.
 */
export async function holdInstallLock() {
  if (!navigator.locks?.request) return undefined;
  return new Promise((resolve) => {
    navigator.locks
      .request(INSTALL_LOCK, { ifAvailable: true }, (lock) => {
        if (!lock) return resolve(null);
        return new Promise((release) => resolve(release));
      })
      .catch(() => resolve(undefined));
  });
}

/** True or false when the browser can say whether a tab holds the install lock, else undefined. */
export async function installLockHeld() {
  if (!navigator.locks?.query) return undefined;
  const { held } = await navigator.locks.query();
  return held.some((lock) => lock.name === INSTALL_LOCK && lock.mode === "exclusive");
}

/** Resolves when no tab holds the install lock any more. Waiting tabs share it for a moment. */
export async function installLockFree() {
  await navigator.locks.request(INSTALL_LOCK, { mode: "shared" }, () => {});
}

/** Asks for persistent storage. Resolves false when unsupported or refused. */
export async function storagePersist() {
  return navigator.storage?.persist ? navigator.storage.persist() : false;
}

export async function storagePersisted() {
  return navigator.storage?.persisted ? navigator.storage.persisted() : false;
}

/** Resolves `{usage, quota}` in bytes, or null when the browser does not say. */
export async function storageEstimate() {
  if (!navigator.storage?.estimate) return null;
  const { usage, quota } = await navigator.storage.estimate();
  return { usage: usage ?? null, quota: quota ?? null };
}

let registration = null;
let retryRegistration = null;
let announceWaiting = null;

/**
 * Registers the service worker. `onWaiting()` fires when a new shell is installed and waiting.
 * Resolves true when a worker is registered.
 */
export async function registerServiceWorker(url, scope, onWaiting) {
  if (!("serviceWorker" in navigator)) return false;
  if (!retryRegistration) {
    // A claim can arrive after the reader has already offered to retry.
    navigator.serviceWorker.addEventListener("controllerchange", () => {
      window.dispatchEvent(new Event("cast-iron-controller-change"));
    });
  }
  retryRegistration = () => registerServiceWorker(url, scope, onWaiting);
  const next = await navigator.serviceWorker.register(url, { scope });
  if (registration === next) return true;
  registration = next;
  // The first worker of a profile takes over by itself (`skipWaiting`, then `clients.claim()`), so
  // it is never an update. WebKit can deliver its `installed` event after the page already has a
  // controller, while `registration.waiting` still names it: the first install then looks like an
  // update and the header shows "update ready" (#683). Remember that worker and skip it.
  const firstWorker =
    !registration.active && !navigator.serviceWorker.controller
      ? registration.installing || registration.waiting
      : null;
  announceWaiting = () => {
    const waiting = registration.waiting;
    // A waiting worker is an update only when it is installed, is not the first one, and a
    // controller exists for it to replace.
    if (waiting && waiting !== firstWorker && waiting.state === "installed" && navigator.serviceWorker.controller) {
      onWaiting();
      return true;
    }
    return false;
  };
  // updatefound may have fired before register() resolved.
  const observe = () => {
    const worker = registration.installing;
    if (worker && worker !== firstWorker) worker.addEventListener("statechange", announceWaiting);
    announceWaiting();
  };
  registration.addEventListener("updatefound", observe);
  observe();
  return true;
}

/** A successful script check can still be followed by a failed shell download. */
export async function checkShellUpdate() {
  if (!registration) throw new Error("App update registration unavailable");
  if (announceWaiting()) return;
  if (!registration.installing) await registration.update();
  const worker = registration.installing;
  if (worker?.state === "installing") {
    await new Promise((resolve) => worker.addEventListener("statechange", resolve, { once: true }));
  }
  if (!announceWaiting() && worker?.state === "redundant") throw new Error("App update failed to install");
}

// A delayed activation can outlive a retry. Keep one listener across attempts.
function reloadOnChange() {
  location.reload();
}

/** Tells the waiting worker to take over and reloads once it controls the page. */
export function applyShellUpdate() {
  // Another tab may already have activated the waiting worker.
  if (!registration?.waiting) return location.reload();
  navigator.serviceWorker.addEventListener("controllerchange", reloadOnChange, { once: true });
  registration.waiting.postMessage({ type: "SKIP_WAITING" });
}

/** Resolves `{ version, date, release }` that the controlling or waiting worker reports, or null. */
export function shellInfo(waiting) {
  const worker = waiting ? registration?.waiting : navigator.serviceWorker?.controller;
  return askWorker(worker, { type: "GET_VERSION" }, 1500);
}

export async function checkOfflineShell(repair) {
  const sw = navigator.serviceWorker;
  if (!sw) return false;
  // Wait for control itself, with a deadline even when register() never settles.
  if (!sw.controller && repair) retryRegistration?.().catch(() => {});
  if (!sw.controller) {
    await new Promise((resolve) => {
      const done = () => {
        clearTimeout(timer);
        sw.removeEventListener("controllerchange", done);
        resolve();
      };
      const timer = setTimeout(done, 5000);
      sw.addEventListener("controllerchange", done);
    });
  }
  const worker = sw.controller;
  const ready = await askWorker(worker, { type: "CHECK_SHELL", repair }, repair ? 30000 : 3000);
  if (worker === sw.controller) return ready === true;
  // An update took over while the old worker was answering.
  return (await askWorker(sw.controller, { type: "CHECK_SHELL" }, 3000)) === true;
}

function askWorker(worker, message, timeout) {
  if (!worker) return Promise.resolve(null);
  return new Promise((resolve) => {
    const channel = new MessageChannel();
    // The port stays open until it is closed, so both paths close it.
    const done = (data) => {
      clearTimeout(timer);
      channel.port1.close();
      resolve(data);
    };
    const timer = setTimeout(() => done(null), timeout);
    channel.port1.onmessage = (event) => done(event.data ?? null);
    try {
      worker.postMessage(message, [channel.port2]);
    } catch {
      done(null);
    }
  });
}

// ---- Install prompt ------------------------------------------------------------------------
// Chromium fires `beforeinstallprompt` once, possibly before the app has started. This module
// loads first, so it holds the event and tells the app through a window event.

/** Window event for "the install prompt appeared or went away". `js.rs` listens for the same name. */
const INSTALL_CHANGE_EVENT = "cast-iron:install-change";

let installPrompt = null;

function installChanged() {
  window.dispatchEvent(new Event(INSTALL_CHANGE_EVENT));
}

window.addEventListener("beforeinstallprompt", (event) => {
  // Stop the browser's own mini-infobar; the app decides where to offer installing.
  event.preventDefault();
  installPrompt = event;
  installChanged();
});

window.addEventListener("appinstalled", () => {
  installPrompt = null;
  installChanged();
});

/** True while a captured install prompt can still be opened. */
export function installAvailable() {
  return installPrompt !== null;
}

/**
 * Opens the browser's install prompt. The event works once, so it is cleared at once.
 * Resolves the user's choice, "accepted" or "dismissed", or null when no prompt is held.
 */
export async function promptInstall() {
  const event = installPrompt;
  if (!event) return null;
  installPrompt = null;
  installChanged();
  await event.prompt();
  const choice = await event.userChoice;
  return choice?.outcome ?? null;
}
