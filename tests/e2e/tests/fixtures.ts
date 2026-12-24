import { readCatalog } from "../catalog.cjs";
import { test as base, expect, type BrowserContext, type Frame, type Locator, type Page } from "@playwright/test";
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { TeardownWindow } from "./teardown-window";

export { expect };
export type { BrowserContext, Locator, Page };

export const ROOT = path.resolve(__dirname, "../../..");
export const DIST = path.join(ROOT, "dist");
/** Compiled library the test expectations come from: what `cargo xtask build-site` packages. */
export const GENERATED = path.resolve(ROOT, "generated/content");

export interface ManifestFile {
  path: string;
  sha256: string;
  bytes: number;
  /** Present when the stored bytes are one gzip member: the decoded hash and size. */
  gzip?: { sha256: string; bytes: number };
}
export interface Manifest {
  schema_version: number;
  content_version: string;
  total_bytes: number;
  entry_count: number;
  files: ManifestFile[];
  /** The pinned corpus tag; absent on an older library. */
  corpus_tag?: string;
  /** What the recent library releases changed, newest first; absent on an older library. */
  releases?: ReleaseNotes[];
}
export interface ReleaseNotes {
  version: string;
  date?: string;
  notes: string[];
}

/**
 * The name of a library file to a reader (its logical path): the manifest path without `.gz` when
 * the row has `gzip`. A row without `gzip` (a library of schema 1 to 7) is its own name.
 */
export function logicalPath(file: ManifestFile): string {
  return file.gzip ? file.path.replace(/\.gz$/, "") : file.path;
}

/** The manifest of the built site, which is what the test server hands out. */
export function distManifest(): Manifest {
  return JSON.parse(fs.readFileSync(path.join(DIST, "content/manifest.json"), "utf8"));
}

function stamped(name: string): string {
  const sw = fs.readFileSync(path.join(DIST, "sw.js"), "utf8");
  const match = new RegExp(`const ${name} = "([^"]+)";`).exec(sw);
  if (!match) throw new Error(`dist/sw.js has no stamped ${name}`);
  return match[1];
}

/** The full shell version stamped into dist/sw.js. Settings shows only its first 8 characters. */
export const distShellVersion = () => stamped("SHELL_VERSION");

/** The app version stamped into dist/sw.js, such as `1.1.0`. */
export const distRelease = () => stamped("SHELL_RELEASE");

/** The app notes that dist ships, newest first. */
export function distNotes(): ReleaseNotes[] {
  return JSON.parse(fs.readFileSync(path.join(DIST, "changelog.json"), "utf8"));
}

/** The Settings value for a library: `v0.1.6 (v48ce0901…)`, or the hash alone. */
export function corpusLabel(manifest: Manifest): string {
  if (!manifest.corpus_tag) return manifest.content_version;
  const short = manifest.content_version.startsWith("v")
    ? manifest.content_version.slice(0, 9)
    : manifest.content_version.slice(0, 8);
  return `${manifest.corpus_tag} (${short}…)`;
}

/** Compiled entries from GENERATED, keyed by id. The expectations come from here. */
export interface Entry {
  id: string;
  kind: string;
  title: string;
  source_ids: string[];
  sources?: { publication: string; page?: string }[];
  /** Archives of Nethys page, as a path relative to `https://aonprd.com/` (#197). */
  aon?: string;
  fields: Record<string, any>;
  race_group?: string;
  body: any[];
  relations?: any[];
}
export interface Stub {
  id: string;
  kind: string;
  title: string;
  source: string;
  shard: string;
}
export interface Corpus {
  version: string;
  entries: Map<string, Entry>;
  catalog: { entries: Stub[]; sources: any[] };
}
let cachedCorpus: Corpus | undefined;
/**
 * The compiled corpus, parsed once per worker. The library is about 29,000
 * entries, so a second parse per spec file would dominate the run's memory and startup.
 */
export function loadCorpus(): Corpus {
  if (cachedCorpus) return cachedCorpus;
  const manifest: Manifest = JSON.parse(fs.readFileSync(path.join(GENERATED, "manifest.json"), "utf8"));
  const built: Manifest = JSON.parse(fs.readFileSync(path.join(DIST, "content/manifest.json"), "utf8"));
  if (built.content_version !== manifest.content_version) {
    throw new Error(
      `The built site has content ${built.content_version}, but the expectations read ` +
        `${manifest.content_version} from ${path.relative(ROOT, GENERATED)}.\n` +
        `Build both from the same library: cargo xtask content && cargo xtask build-site`,
    );
  }
  const dir = path.join(GENERATED, manifest.content_version, "entries");
  const entries = new Map<string, Entry>();
  // GENERATED holds both layers (schema 8): the decoded `<name>.json` and the stored `<name>.json.gz`.
  for (const file of fs.readdirSync(dir).filter((name) => name.endsWith(".json")).sort()) {
    for (const entry of JSON.parse(fs.readFileSync(path.join(dir, file), "utf8"))) entries.set(entry.id, entry);
  }
  const catalog = readCatalog(path.join(GENERATED, manifest.content_version));
  cachedCorpus = { version: manifest.content_version, entries, catalog };
  return cachedCorpus;
}

export interface BacklinkSourceRow {
  source: string;
  anchor?: string;
}

/**
 * The reverse body-link index from GENERATED, target id to its sources. The descriptor names
 * the shard count, so the loader follows whatever the compiler wrote. An older library has
 * no descriptor and returns an empty map.
 */
export function loadBacklinks(): Map<string, BacklinkSourceRow[]> {
  const manifest: Manifest = JSON.parse(fs.readFileSync(path.join(GENERATED, "manifest.json"), "utf8"));
  const descriptorPath = path.join(GENERATED, manifest.content_version, "backlinks.json");
  const out = new Map<string, BacklinkSourceRow[]>();
  if (!fs.existsSync(descriptorPath)) return out;
  const descriptor = JSON.parse(fs.readFileSync(descriptorPath, "utf8")) as { shards: number };
  for (let i = 0; i < descriptor.shards; i++) {
    const shardPath = path.join(
      GENERATED,
      manifest.content_version,
      "backlinks",
      `${String(i).padStart(2, "0")}.json`,
    );
    const shard = JSON.parse(fs.readFileSync(shardPath, "utf8")) as [
      string,
      [string, string | null][],
    ][];
    for (const [target, rows] of shard) {
      out.set(
        target,
        rows.map(([source, anchor]) => (anchor ? { source, anchor } : { source })),
      );
    }
  }
  return out;
}

/** Test-only controls of `server.mjs`. */
export class ServerControl {
  constructor(private origin: string) {}
  private async post(route: string, body: object = {}) {
    const response = await fetch(`${this.origin}/__test/${route}`, { method: "POST", body: JSON.stringify(body) });
    if (!response.ok) throw new Error(`test server ${route}: HTTP ${response.status}`);
  }
  reset() {
    return this.post("reset");
  }
  /** Fault for one path under /cast-iron/: corrupt, stall ({once} stalls only the first request), abort, slow ({ms}), or status ({status}). */
  hook(relPath: string, mode: "corrupt" | "stall" | "abort" | "slow" | "status", extra: object = {}) {
    return this.post("hook", { path: relPath, mode, ...extra });
  }
  unhook(relPath: string) {
    return this.post("hook", { path: relPath, mode: "none" });
  }
  refuse(on: boolean) {
    return this.post("refuse", { on });
  }
  overlay(dir: string | null) {
    return this.post("overlay", { dir });
  }
  /** Another shell: its own version and index.html, and with `date` another release date. */
  shellVersion(version: string, date?: string) {
    return this.post("shell", { version, date });
  }
  /** Another sw.js with the same shell hash, as a deployment that changes only the content gives. */
  shellDate(date: string) {
    return this.post("shell", { date });
  }
  /** Another app release. `release: null` is a worker of v1.0.0, which reports no version. */
  shellRelease(version: string, release: string | null, notes: ReleaseNotes[]) {
    return this.post("shell", { version, release, notes });
  }
  async state(): Promise<{ log: string[]; counts: Record<string, number>; stalled: number }> {
    return (await fetch(`${this.origin}/__test/state`)).json();
  }
  /** Request paths since the last clear, relative to /cast-iron/. */
  async requests(): Promise<string[]> {
    const { log } = await this.state();
    return log.map((p) => p.replace(/^\/cast-iron\//, ""));
  }
  /** Forget the request log but keep hooks, overlay and the refuse flag. */
  async clearLog() {
    await this.post("clear-log");
  }
}

const LOCAL_HOSTS = new Set(["127.0.0.1", "localhost", "[::1]"]);

/**
 * Listens to the frame's `navigated` event, which tells a new document from a same-document change
 * (`newDocument`). Playwright's public `framenavigated` event does not. This reads the client
 * frame's internal emitter, so it is tied to the pinned Playwright version: it fails loudly when
 * the emitter is gone, and `console-guard.spec.ts` covers the behaviour.
 */
function onFrameNavigated(frame: Frame, listener: (event: { newDocument?: unknown; error?: string }) => void) {
  const emitter = (frame as unknown as { _eventEmitter?: { on(name: string, fn: typeof listener): void } })._eventEmitter;
  if (!emitter) throw new Error("Playwright no longer exposes the frame's navigated event; update the console guard");
  emitter.on("navigated", listener);
}

class Guard {
  console: string[] = [];
  external: string[] = [];
  /** WebKit teardown errors that were not counted, with the navigation they arrived in (see `watch`). */
  teardown: string[] = [];
  private allowed: RegExp[] = [];
  /** Tolerate console errors that match, for tests that cause an error on purpose. */
  allow(pattern: RegExp) {
    this.allowed.push(pattern);
  }
  watch(context: BrowserContext) {
    context.on("request", (request) => {
      const { hostname, protocol } = new URL(request.url());
      if (/^https?:$/.test(protocol) && !LOCAL_HOSTS.has(hostname)) this.external.push(request.url());
    });
    const hook = (page: Page) => {
      page.on("console", (m) => {
        if (m.type() === "error") this.console.push(`console.error: ${m.text()} (${page.url()})`);
      });
      // WebKit reports "Context is stopped" as a page error while it tears down a document that a
      // service worker controls (docs/decisions/2026-11-17-webkit-context-stopped-at-teardown.md).
      // It is tolerated only from the main frame's navigation request until the new document
      // commits or the navigation fails (`TeardownWindow`). The same message at any other time
      // still fails the test, and each tolerated one is recorded in `teardown`.
      const teardownWindow = new TeardownWindow();
      page.on("request", (r) => {
        if (r.isNavigationRequest() && r.frame() === page.mainFrame()) teardownWindow.begin(r, r.url());
      });
      page.on("requestfailed", (r) => {
        if (r.isNavigationRequest() && r.frame() === page.mainFrame()) teardownWindow.fail(r);
      });
      // Not `framenavigated`: it also fires for a same-document URL change of the old page
      // (`pushState`, `replaceState`, a hash change), which does not end the teardown.
      onFrameNavigated(page.mainFrame(), (event) => teardownWindow.navigated(event));
      page.on("pageerror", (e) => {
        const navigating = teardownWindow.navigating;
        if (navigating !== null && e.message === "Context is stopped" && page.context().browser()?.browserType().name() === "webkit") {
          this.teardown.push(`${e.message} while navigating to ${navigating}`);
          return;
        }
        this.console.push(`pageerror: ${e.message}`);
      });
    };
    context.on("page", hook);
    context.pages().forEach(hook);
    // A CSP violation is also a console error in every browser; this makes the cause explicit.
    void context.addInitScript(() => {
      document.addEventListener("securitypolicyviolation", (e) =>
        console.error(`CSP violation: ${e.violatedDirective} ${e.blockedURI}`),
      );
    });
  }
  problems(): string[] {
    const errors = this.console.filter((line) => !this.allowed.some((p) => p.test(line)));
    return [...errors, ...this.external.map((u) => `request to a non-local host: ${u}`)];
  }
}

export interface Fixtures {
  server: ServerControl;
  guard: Guard;
  /** Opens a browser context on a profile directory that survives close(), as a real browser session does. */
  openProfile: (options?: { offline?: boolean }) => Promise<BrowserContext>;
}

/**
 * One test server per worker, on a port the OS picks. Hooks, overlays and the request log
 * belong to one worker, so workers can run in parallel, and two runs on one machine never
 * fight over a port.
 */
export const test = base.extend<Fixtures & { _auto: void }, { serverOrigin: string }>({
  serverOrigin: [
    async ({}, use) => {
      const { startServer } = await import("../server.mjs");
      const { server, port } = await startServer({ dist: DIST, port: 0 });
      await use(`http://127.0.0.1:${port}`);
      server.closeAllConnections();
      await new Promise((resolve) => server.close(resolve));
    },
    { scope: "worker" },
  ],
  baseURL: async ({ serverOrigin }, use) => {
    await use(`${serverOrigin}/cast-iron/`);
  },
  server: async ({ baseURL }, use) => {
    const server = new ServerControl(new URL(baseURL!).origin);
    await server.reset();
    await use(server);
    await server.reset();
  },
  guard: async ({}, use, testInfo) => {
    const guard = new Guard();
    await use(guard);
    // The tolerated WebKit teardown errors stay reviewable in the report and the CI log.
    for (const line of guard.teardown) testInfo.annotations.push({ type: "webkit-teardown-error", description: line });
    expect(guard.problems(), "console errors, CSP violations or third-party requests").toEqual([]);
  },
  // Every context gets the guard, including the default one.
  context: async ({ context, guard }, use) => {
    guard.watch(context);
    await use(context);
  },
  openProfile: async ({ browserName, playwright, guard, baseURL, viewport, userAgent, server }, use) => {
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "cast-iron-e2e-"));
    const opened: BrowserContext[] = [];
    await use(async (options = {}) => {
      const context = await playwright[browserName].launchPersistentContext(dir, {
        baseURL,
        viewport,
        userAgent,
        serviceWorkers: "allow",
      });
      guard.watch(context);
      if (options.offline) await goOffline(context, server);
      opened.push(context);
      return context;
    });
    for (const context of opened) await context.close().catch(() => {});
    fs.rmSync(dir, { recursive: true, force: true });
  },
});

/**
 * Copies a closed browser profile for one test. A profile is large, and every test starts from
 * its own copy so no test can inherit another test's storage. APFS clones (macOS) and reflinks
 * (Linux) make the copy cost almost nothing; a plain recursive copy is the fallback.
 */
function copyProfile(source: string, target: string) {
  const attempt = (program: string, args: string[]) => {
    fs.rmSync(target, { recursive: true, force: true });
    execFileSync(program, args, { stdio: "ignore" });
  };
  try {
    if (process.platform === "darwin") return attempt("cp", ["-c", "-R", source, target]);
    if (process.platform === "linux") return attempt("cp", ["-a", "--reflink=auto", source, target]);
  } catch {
    // Fall through to the portable copy below.
  }
  fs.rmSync(target, { recursive: true, force: true });
  fs.cpSync(source, target, { recursive: true, verbatimSymlinks: true });
}

/**
 * Tests that do not exercise installation itself use this test object instead of `test`. A
 * worker-scoped fixture installs the library once into a persistent profile; each test copies
 * that profile and opens it on the worker's own origin. Installation-dependent specs keep the
 * default `test`, whose context is a clean profile.
 */
export const installedTest = test.extend<{}, { preinstalledProfile: string }>({
  preinstalledProfile: [
    async ({ browserName, playwright, serverOrigin }, use) => {
      const dir = fs.mkdtempSync(path.join(os.tmpdir(), "cast-iron-e2e-install-"));
      if (browserName === "firefox") {
        // Firefox is not in CI. It falls back to the clean profile and installs per test.
        await use(dir);
        fs.rmSync(dir, { recursive: true, force: true });
        return;
      }
      const context = await playwright[browserName].launchPersistentContext(dir, {
        baseURL: `${serverOrigin}/cast-iron/`,
        serviceWorkers: "allow",
      });
      try {
        const page = context.pages()[0] ?? (await context.newPage());
        const { activeLibrary, installLibrary, waitControlled } = await import("./helpers");
        await installLibrary(page);
        await waitControlled(page);
        if (!(await activeLibrary(page))) throw new Error("the pre-installed profile has no active library");
      } catch (error) {
        await context.close().catch(() => {});
        fs.rmSync(dir, { recursive: true, force: true });
        throw error;
      }
      await context.close().catch(() => {});
      await use(dir);
      try {
        fs.rmSync(dir, { recursive: true, force: true });
      } catch {
        // Leave a locked profile for the OS to clean rather than failing every test in the worker.
      }
    },
    { scope: "worker" },
  ],
  // The copy is private to one test, so a failure in another test can never leave state here.
  // Nothing is shared after the worker fixture closes its own context above.
  context: async (
    {
      preinstalledProfile,
      guard,
      baseURL,
      viewport,
      userAgent,
      browserName,
      playwright,
      deviceScaleFactor,
      isMobile,
      hasTouch,
      screen,
    },
    use,
  ) => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), "cast-iron-e2e-profile-"));
    const dir = path.join(root, "profile");
    copyProfile(preinstalledProfile, dir);
    const context = await playwright[browserName].launchPersistentContext(dir, {
      baseURL,
      viewport,
      userAgent,
      serviceWorkers: "allow",
      ...(deviceScaleFactor === undefined ? {} : { deviceScaleFactor }),
      ...(isMobile ? { isMobile } : {}),
      ...(hasTouch ? { hasTouch } : {}),
      ...(screen ? { screen } : {}),
    });
    guard.watch(context);
    const { expectPreinstalled } = await import("./helpers");
    expectPreinstalled(browserName !== "firefox");
    try {
      await use(context);
    } finally {
      expectPreinstalled(false);
    }
    await context.close().catch(() => {});
    try {
      fs.rmSync(root, { recursive: true, force: true });
    } catch {
      // A browser that still holds a file must not fail an otherwise finished test.
    }
  },
});

/**
 * Offline for real: the browser is told it has no network, and the server also drops every
 * connection, so a service worker fetch cannot succeed even where the emulation does not reach it.
 */
export async function goOffline(context: BrowserContext, server: ServerControl) {
  await context.setOffline(true);
  await server.refuse(true);
}
export async function goOnline(context: BrowserContext, server: ServerControl) {
  await context.setOffline(false);
  await server.refuse(false);
}
