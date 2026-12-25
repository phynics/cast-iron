// Static server for the acceptance tests. Dev and test only; it is not part of the product.
//
// It serves an existing `dist/` at /cast-iron/ (or another `prefix`) and adds test hooks under /__test/:
//   GET  /__test/state                   request log and counts since the last reset
//   POST /__test/clear-log               forget the request log, keep hooks
//   POST /__test/reset                   clear counts, hooks, overlay and the refuse flag
//   POST /__test/hook    {path, mode...} per-path fault: corrupt | rewrite {from, to} | stall (once) | abort | slow | status
//   POST /__test/refuse  {on: bool}      destroy every request (a server that is not there)
//   POST /__test/overlay {dir}           serve content/* from `dir` first (alternative library)
//   POST /__test/shell {version?, date?, release?, notes?}
//                                        serve sw.js with an alternative shell version, date or app
//                                        version (null: a worker of v1.0.0, which reports none), and
//                                        changelog.json with other notes. Another version also has
//                                        another index.html, as every real one does. sw.js lists the
//                                        hash of each file as it is served
// Paths in hooks are relative to the prefix, such as "content/v123/entries/spell-000.json".

import crypto from "node:crypto";
import http from "node:http";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const TYPES = {
  ".html": "text/html; charset=utf-8",
  ".js": "text/javascript; charset=utf-8",
  ".mjs": "text/javascript; charset=utf-8",
  ".css": "text/css; charset=utf-8",
  ".json": "application/json",
  ".txt": "text/plain; charset=utf-8",
  ".webmanifest": "application/manifest+json",
  ".wasm": "application/wasm",
  ".svg": "image/svg+xml",
  ".png": "image/png",
  ".bin": "application/octet-stream",
  // GitHub Pages serves a committed .gz file as application/gzip with no Content-Encoding, so
  // the browser does not decode it and `fetch` returns the stored bytes (design 2026-11-27, 3).
  ".gz": "application/gzip",
};

export function startServer({ dist, port, prefix = "/cast-iron/", host = "127.0.0.1" }) {
  const root = path.resolve(dist);
  const state = { log: [], hooks: new Map(), overlay: null, shellVersion: null, shellDate: null, shellRelease: undefined, shellNotes: null, refuse: false, stalled: new Set() };
  const reset = () => {
    state.log = [];
    state.hooks.clear();
    state.overlay = null;
    state.shellVersion = null;
    state.shellDate = null;
    state.shellRelease = undefined;
    state.shellNotes = null;
    state.refuse = false;
    for (const res of state.stalled) res.destroy();
    state.stalled.clear();
  };

  const inside = (base, rel) => {
    const dir = path.resolve(base);
    const file = path.resolve(dir, rel);
    return file.startsWith(dir + path.sep) && fs.existsSync(file) && fs.statSync(file).isFile() ? file : null;
  };
  // The overlay (an alternative library) answers for content/ only and falls back to dist.
  const resolveFile = (rel) =>
    (state.overlay && rel.startsWith("content/") ? inside(state.overlay, rel) : null) ?? inside(root, rel);

  // A shell file as the alternative shell has it, without the faults of a hook.
  const shellFile = (rel, body) => {
    if (rel === "index.html" && state.shellVersion) return Buffer.concat([body, Buffer.from(`<!-- ${state.shellVersion} -->\n`)]);
    if (rel === "changelog.json" && state.shellNotes) return Buffer.from(JSON.stringify(state.shellNotes));
    return body;
  };
  const sha256 = (body) => crypto.createHash("sha256").update(body).digest("hex");

  const readBody = (req) =>
    new Promise((resolve) => {
      const chunks = [];
      req.on("data", (c) => chunks.push(c));
      req.on("end", () => resolve(Buffer.concat(chunks).toString()));
    });

  const json = (res, value, status = 200) => {
    res.writeHead(status, { "Content-Type": "application/json", "Cache-Control": "no-store" });
    res.end(JSON.stringify(value));
  };

  async function control(req, res, pathname) {
    if (pathname === "/__test/state") {
      const counts = {};
      for (const p of state.log) counts[p] = (counts[p] ?? 0) + 1;
      return json(res, { log: state.log, counts, stalled: state.stalled.size });
    }
    if (req.method !== "POST") return json(res, { error: "POST expected" }, 405);
    const body = JSON.parse((await readBody(req)) || "{}");
    if (pathname === "/__test/reset") reset();
    else if (pathname === "/__test/clear-log") state.log = [];
    else if (pathname === "/__test/hook") {
      if (body.mode === "none") state.hooks.delete(body.path);
      else state.hooks.set(body.path, body);
    }
    else if (pathname === "/__test/refuse") state.refuse = Boolean(body.on);
    else if (pathname === "/__test/overlay") state.overlay = body.dir ? path.resolve(body.dir) : null;
    else if (pathname === "/__test/shell") {
      const { version, date, release, notes } = body;
      if (version !== undefined && !/^[a-zA-Z0-9_-]+$/.test(version)) {
        return json(res, { error: "invalid shell version" }, 400);
      }
      if (date !== undefined && !/^\d{4}-\d{2}-\d{2}$/.test(date)) {
        return json(res, { error: "invalid shell date" }, 400);
      }
      if (release != null && !/^\d+\.\d+\.\d+$/.test(release)) {
        return json(res, { error: "invalid app version" }, 400);
      }
      state.shellRelease = release;
      state.shellNotes = notes ?? null;
      state.shellVersion = version ?? null;
      state.shellDate = date ?? null;
    }
    else return json(res, { error: "unknown control" }, 404);
    return json(res, { ok: true });
  }

  const server = http.createServer(async (req, res) => {
    const url = new URL(req.url, "http://localhost");
    const pathname = url.pathname;
    if (pathname.startsWith("/__test/")) return control(req, res, pathname);

    if (state.refuse) {
      state.log.push(pathname + " (refused)");
      return req.socket.destroy();
    }
    state.log.push(pathname);

    // Like GitHub Pages: the folder without its slash goes to the folder.
    if (prefix !== "/" && `${pathname}/` === prefix) {
      res.writeHead(301, { Location: prefix });
      return res.end();
    }
    if (pathname === "/" && prefix !== "/") {
      res.writeHead(302, { Location: prefix });
      return res.end();
    }
    if (!pathname.startsWith(prefix)) {
      res.writeHead(404);
      return res.end("not found");
    }
    const rel = decodeURIComponent(pathname.slice(prefix.length)) || "index.html";
    const hook = state.hooks.get(rel);
    if (hook?.mode === "abort") return req.socket.destroy();
    if (hook?.mode === "status") {
      res.writeHead(hook.status ?? 500);
      return res.end("hooked");
    }
    const file = resolveFile(rel);
    if (!file) {
      res.writeHead(404, { "Content-Type": "text/plain" });
      return res.end("not found");
    }
    let body = fs.readFileSync(file);
    if (rel === "sw.js" && state.shellVersion) {
      body = Buffer.from(body.toString().replace(/const SHELL_VERSION = "[^"]+";/,
        `const SHELL_VERSION = "${state.shellVersion}";`));
    }
    if (rel === "sw.js" && state.shellDate) {
      body = Buffer.from(body.toString().replace(/const SHELL_DATE = "[^"]*";/,
        `const SHELL_DATE = "${state.shellDate}";`));
    }
    if (rel === "sw.js" && state.shellRelease !== undefined) {
      body = Buffer.from(state.shellRelease === null
        ? body.toString().replace(", release: RELEASE", "")
        : body.toString().replace(/const SHELL_RELEASE = "[^"]*";/, `const SHELL_RELEASE = "${state.shellRelease}";`));
    }
    if (rel === "sw.js") {
      body = Buffer.from(body.toString().replace(/const SHELL_FILES = (\[.*?\]);/, (_, list) =>
        `const SHELL_FILES = ${JSON.stringify(JSON.parse(list).map(([name]) =>
          [name, sha256(shellFile(name, fs.readFileSync(path.join(root, name))))]))};`));
    }
    body = shellFile(rel, body);
    if (hook?.mode === "rewrite") body = Buffer.from(body.toString().replaceAll(hook.from, hook.to));
    if (hook?.mode === "corrupt") {
      body = Buffer.from(body);
      body[Math.min(100, body.length - 1)] ^= 0x01; // same length, different hash
    }
    res.writeHead(200, {
      "Content-Type": TYPES[path.extname(file)] ?? "application/octet-stream",
      "Content-Length": body.length,
      "Cache-Control": "no-cache",
    });
    if (hook?.mode === "stall") {
      // Send a first part, then hold the response open until the client leaves or reset().
      // With `once`, only the first request stalls: a retry gets the file.
      if (hook.once) state.hooks.delete(rel);
      state.stalled.add(res);
      res.on("close", () => state.stalled.delete(res));
      return res.write(body.subarray(0, Math.min(1024, body.length)));
    }
    if (hook?.mode === "slow") {
      // Dribble the body out in 16 KB pieces, `ms` apart.
      let at = 0;
      const timer = setInterval(() => {
        if (res.destroyed || at >= body.length) {
          clearInterval(timer);
          if (!res.destroyed) res.end();
          return;
        }
        res.write(body.subarray(at, at + 16384));
        at += 16384;
      }, hook.ms ?? 50);
      res.on("close", () => clearInterval(timer));
      return;
    }
    res.end(body);
  });

  return new Promise((resolve, reject) => {
    server.once("error", reject);
    // Port 0 asks the OS for a free port; the caller reads the one it got.
    server.listen(port, host, () => resolve({ server, port: server.address().port, reset }));
  });
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const dist = process.env.E2E_DIST ?? path.resolve(here, "../../dist");
  const port = Number(process.env.E2E_PORT ?? 4318);
  if (!fs.existsSync(path.join(dist, "index.html")) || !fs.existsSync(path.join(dist, "content/manifest.json"))) {
    console.error(
      `\nNo built site at ${dist}.\nBuild it first from the repository root:\n  cargo xtask build-site\n`,
    );
    process.exit(1);
  }
  await startServer({ dist, port });
  console.log(`serving ${dist} at http://127.0.0.1:${port}/cast-iron/`);
}
