// Cast Iron service worker. It caches the app shell only. Library content lives in the
// Cache API under cast-iron-content-<version> and is read by the app itself, never here.
//
// `xtask stamp-shell` fills in the constants below in dist/sw.js. Do not repeat their
// placeholder text elsewhere in this file: the stamper replaces every occurrence.
"use strict";

const SHELL_VERSION = "__SHELL_VERSION__";
// One [path, SHA-256] pair for each file.
const SHELL_FILES = "__SHELL_FILES__";
const SHELL_DATE = "__SHELL_DATE__";
const SHELL_RELEASE = "__SHELL_RELEASE__";

// An unstamped copy (trunk serve, or a plain file server) has a string instead of a list.
// It then caches nothing and leaves every request to the network.
const DEV = !Array.isArray(SHELL_FILES);
const VERSION = DEV ? "dev" : SHELL_VERSION;
// The commit date, or null when the build had no git checkout (a tarball build).
const DATE = DEV || !SHELL_DATE ? null : SHELL_DATE;
// The app version that a reader sees, such as 1.1.0. VERSION is the hash of the shell files.
const RELEASE = DEV ? null : SHELL_RELEASE;
const SHELL_PREFIX = "cast-iron-shell-";
const SHELL_CACHE = SHELL_PREFIX + VERSION;

// All URLs are relative to the scope, so one build works at / and in any folder.
const SCOPE = self.registration.scope;
const scoped = (path) => new URL(path, SCOPE).href;
const SHELL_URLS = new Map(DEV ? [] : SHELL_FILES.map(([path, sha]) => [scoped(path), sha]));
const INDEX_URL = scoped("index.html");

self.addEventListener("install", (event) => {
  event.waitUntil(
    (async () => {
      if (!DEV) {
        // Every shell file must be here with the right bytes before anything is written. One
        // failure fails the install. A deployment that keeps the shell hash installs into the
        // cache that the active worker serves from, so that cache must stay untouched.
        const files = await Promise.all(
          [...SHELL_URLS].map(async ([url, sha]) => [url, await shellFile(url, sha)]),
        );
        const existed = await caches.has(SHELL_CACHE);
        const cache = await caches.open(SHELL_CACHE);
        try {
          await Promise.all(files.map(([url, response]) => cache.put(url, response)));
        } catch (error) {
          // A write can fail, for example on a full disk. Remove only a cache that this install
          // created: another worker may serve from one that was here before.
          if (!existed) await caches.delete(SHELL_CACHE);
          throw error;
        }
      }
      // The first install takes over at once. An update waits for the app to ask, so that code
      // never changes under a user who is reading.
      if (!self.registration.active) await self.skipWaiting();
    })(),
  );
});

// The shell file at `url` with the hash `sha`: from the shell that is here already, else from the
// browser's HTTP cache, where the page has just put most files of a first visit, else from the
// network. The hash decides each time, so a file is reused only when its bytes are the same.
async function shellFile(url, sha) {
  for (const cacheName of await caches.keys()) {
    if (!cacheName.startsWith(SHELL_PREFIX)) continue;
    const kept = await whole(caches.match(url, { cacheName })).catch(() => null);
    if (kept?.sha === sha) return kept.response;
  }
  const near = await whole(fetch(url)).catch(() => null);
  if (near?.sha === sha) return near.response;
  const last = await whole(fetch(new Request(url, { cache: "reload" })));
  if (last.sha === sha || (url === INDEX_URL && isThisPage(last.body))) return last.response;
  throw new Error(`${url}: not the file of this app version`);
}

// Security software can add a script to every page on its way to the reader. Our CSP blocks the
// script and the app works, so such a page must not stop every install. It still names the
// script, WASM and style files of this version; the page of another version names others.
function isThisPage(body) {
  const page = new TextDecoder().decode(body);
  return SHELL_FILES.every(([path]) => !/^[^/]+\.(js|wasm|css)$/.test(path) || page.includes(path));
}

// The answer with its whole body and the SHA-256 of that. Fails for a miss and an HTTP error.
async function whole(answer) {
  const response = await answer;
  if (!response) throw new Error("not cached");
  if (!response.ok) throw new Error(`${response.url}: HTTP ${response.status}`);
  const kept = response.clone();
  // A body can still fail while it streams, so read all of it here.
  const body = await response.arrayBuffer();
  const digest = new Uint8Array(await crypto.subtle.digest("SHA-256", body));
  const sha = Array.from(digest, (byte) => byte.toString(16).padStart(2, "0")).join("");
  // The answer itself where possible: Chrome keeps compiled WASM beside an answer from the network,
  // and not beside a new one around the same bytes (#1135). A page may not be opened with an answer
  // that was redirected, as some hosts do with index.html, so that one is built again.
  return { response: response.redirected ? new Response(body, response) : kept, body, sha };
}

self.addEventListener("activate", (event) => {
  event.waitUntil(
    (async () => {
      // Only shell caches. Content caches (cast-iron-content-*) hold the user's library.
      const names = await caches.keys();
      await Promise.all(
        names
          .filter((name) => name.startsWith(SHELL_PREFIX) && name !== SHELL_CACHE)
          .map((name) => caches.delete(name)),
      );
      await self.clients.claim();
    })(),
  );
});

self.addEventListener("message", (event) => {
  const message = event.data;
  if (!message || typeof message !== "object") return;
  if (message.type === "SKIP_WAITING") {
    event.waitUntil(self.skipWaiting());
  } else if (message.type === "CHECK_SHELL" && event.ports[0]) {
    const reply = (ready) => event.ports[0].postMessage(ready);
    event.waitUntil(checkShell(message.repair === true).then(reply, () => reply(false)));
  } else if (message.type === "GET_VERSION" && event.ports[0]) {
    event.ports[0].postMessage({ version: VERSION, date: DATE, release: RELEASE });
  }
});

// A controlling worker can outlive its cached files. The install verified their
// hashes. Check presence without fetching anything unless the reader asks to retry.
async function checkShell(repair) {
  if (DEV || (!repair && !(await caches.has(SHELL_CACHE)))) return false;
  const cache = await caches.open(SHELL_CACHE);
  const stored = new Set((await cache.keys()).map((request) => request.url));
  for (const [url, sha] of SHELL_URLS) {
    if (stored.has(url)) continue;
    if (!repair) return false;
    await cache.put(url, await shellFile(url, sha));
  }
  return true;
}

self.addEventListener("fetch", (event) => {
  const request = event.request;
  if (DEV || request.method !== "GET") return;
  const url = new URL(request.url);
  if (url.origin !== self.location.origin || !request.url.startsWith(SCOPE)) return;
  // Library content is never cached here: manifest.json is network only, and versioned
  // files are read from the Cache API by the app.
  const path = request.url.slice(SCOPE.length).split(/[?#]/)[0];
  if (path.startsWith("content/")) return;

  if (request.mode === "navigate") {
    // index.html names its files relative to its own address, so it only works in the folder of
    // the scope. A deeper address goes there first; the browser keeps the #/ part.
    event.respondWith(path.includes("/") ? Response.redirect(SCOPE) : serveIndex(request));
  } else if (SHELL_URLS.has(url.origin + url.pathname)) {
    event.respondWith(cacheFirst(request, url.origin + url.pathname));
  }
});

async function serveIndex(request) {
  const cached = await caches.match(INDEX_URL, { cacheName: SHELL_CACHE });
  return cached || fetch(request);
}

async function cacheFirst(request, key) {
  const cached = await caches.match(key, { cacheName: SHELL_CACHE });
  return cached || fetch(request);
}
