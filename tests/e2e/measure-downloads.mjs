// Local installer experiment for #1285. Run from the repository root on each build.
// stdout is JSON Lines, including every timed request in milliseconds from the click.
import assert from "node:assert/strict";
import crypto from "node:crypto";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { chromium, devices } from "playwright";
import { startServer } from "./server.mjs";

const dist = path.resolve(process.argv[2] ?? "dist");
const manifest = JSON.parse(fs.readFileSync(path.join(dist, "content/manifest.json")));
const { content_version: version, files } = manifest;
const prefix = `content/${version}/`;
const kept = Math.floor(files.length / 3);

// Install a valid predecessor with the same decoded content. Change only the gzip
// timestamp on alternate rows, so half need fetching when updating to the real build.
function predecessor(dir) {
  const previous = "v1285";
  const rows = files.map((file, i) => {
    const rel = file.path.replace(version, previous);
    const dest = path.join(dir, "content", rel);
    const source = path.join(dist, "content", file.path);
    fs.mkdirSync(path.dirname(dest), { recursive: true });
    if (i % 2 === 0) {
      fs.symlinkSync(source, dest);
      return { ...file, path: rel };
    }
    assert(file.gzip);
    const body = fs.readFileSync(source);
    body[4] ^= 1;
    fs.writeFileSync(dest, body);
    return { ...file, path: rel, sha256: crypto.createHash("sha256").update(body).digest("hex") };
  });
  fs.writeFileSync(path.join(dir, "content/manifest.json"),
    JSON.stringify({ ...manifest, content_version: previous, files: rows }));
}

// Exact peak over half-open windows. Sample complete windows every 50 ms for
// the time distribution, including spans without any starts at the end.
function windows(starts, finish, width) {
  const count = t => starts.filter(s => t <= s && s < t + width).length;
  const peak = Math.max(...starts.map(count));
  const samples = [];
  for (let t = starts[0]; t + width <= finish; t += 50) samples.push(count(t));
  if (!samples.length) return { peak };
  samples.sort((a, b) => a - b);
  const mean = samples.reduce((a, b) => a + b) / samples.length;
  const variance = samples.reduce((sum, n) => sum + (n - mean) ** 2, 0) / samples.length;
  return { peak, median: samples[Math.floor(samples.length / 2)], sd: +Math.sqrt(variance).toFixed(2) };
}

async function measure(page, scenario, mbps, latency) {
  reset();
  const update = scenario === "update";
  const resume = scenario === "resume";
  if (update) await control("overlay", { dir });
  await page.goto(base);
  const download = page.getByRole("button", { name: "Download", exact: true });
  await download.waitFor();
  await page.evaluate(() => navigator.serviceWorker.ready);
  if (update) {
    await download.click();
    await page.getByRole("navigation", { name: "Primary" }).waitFor();
    await control("overlay", { dir: null });
    await page.goto(base + "#/settings/about");
    await page.getByRole("button", { name: "Check now", exact: true }).click();
  } else if (resume) {
    await page.evaluate(async ({ version, paths, total }) => {
      const cache = await caches.open("cast-iron-content-" + version);
      await cache.addAll(paths);
      await new Promise((resolve, reject) => {
        const open = indexedDB.open("cast-iron");
        open.onerror = () => reject(open.error);
        open.onsuccess = () => {
          const db = open.result;
          const tx = db.transaction("meta", "readwrite");
          tx.objectStore("meta").put({
            content_version: version, started_at: Date.now(), files_total: total,
          }, "pending_install");
          tx.oncomplete = () => { db.close(); resolve(); };
          tx.onerror = () => reject(tx.error);
        };
      });
    }, { version, paths: files.slice(0, kept).map(f => "content/" + f.path), total: files.length });
    await page.reload();
  }
  const name = update ? "Download library update" : resume ? "Resume" : "Download";
  const button = page.getByRole("button", { name, exact: true });
  await button.waitFor();
  const cdp = await page.context().newCDPSession(page);
  await cdp.send("Network.enable");
  await cdp.send("Network.emulateNetworkConditions", {
    offline: false, latency, downloadThroughput: mbps * 125000, uploadThroughput: -1,
  });
  await control("clear-log");
  await page.evaluate(() => {
    performance.clearResourceTimings();
    performance.setResourceTimingBufferSize(2000);
    document.addEventListener("click", () => performance.mark("download"), { capture: true, once: true });
  });
  await button.click();
  const ready = update ? '[data-testid="update-status"]' : 'nav[aria-label="Primary"]';
  const result = await page.waitForFunction(({ ready, update, prefix }) => {
    const el = document.querySelector(ready);
    if (!el || (update && el.textContent !== "Library updated")) return false;
    const start = performance.getEntriesByName("download")[0].startTime;
    const root = new URL(prefix, document.baseURI).href;
    const requests = performance.getEntriesByType("resource").filter(e => e.name.startsWith(root))
      .map(e => [e.name.slice(root.length), e.requestStart - start, e.responseEnd - start]);
    return { readyMs: performance.now() - start, requests };
  }, { ready, update, prefix }, { timeout: 180000 });
  const { readyMs, requests } = await result.jsonValue();
  const log = (await (await fetch(origin + "/__test/state")).json()).log;
  const actual = log.filter(p => p.startsWith("/cast-iron/" + prefix)).map(p => p.split(prefix)[1]);
  const expected = files.filter((_, i) => update ? i % 2 : !resume || i >= kept);
  assert.deepEqual(requests.map(r => r[0]).sort(), actual.sort());
  assert.deepEqual([...new Set(actual)].sort(), expected.map(f => f.path.slice(version.length + 1)).sort());
  const starts = requests.map(r => r[1]).sort((a, b) => a - b);
  const finish = Math.max(...requests.map(r => r[2]));
  const gap = Math.max(...starts.map((s, i) => (starts[i + 1] ?? finish) - s));
  const stats = { version, scenario, mbps, latency, count: starts.length, retries: starts.length - expected.length,
    one: windows(starts, finish, 1000), five: windows(starts, finish, 5000),
    gapMs: Math.round(gap), finishMs: Math.round(finish), readyMs: Math.round(readyMs) };
  console.error(JSON.stringify(stats));
  console.log(JSON.stringify({ ...stats, requests }));
}

const { server, port, reset } = await startServer({ dist, port: 0 });
const origin = "http://127.0.0.1:" + port;
const base = origin + "/cast-iron/";
async function control(action, body = {}) {
  const res = await fetch(origin + "/__test/" + action, { method: "POST", body: JSON.stringify(body) });
  assert(res.ok);
  await res.text();
}
const dir = fs.mkdtempSync(path.join(os.tmpdir(), "cast-iron-downloads-"));
const browser = await chromium.launch();
try {
  predecessor(dir);
  for (const [mbps, latency] of [[60, 20], [12, 80]]) {
    for (const scenario of ["fresh", "update", "resume"]) {
      const page = await browser.newPage(devices["Pixel 7"]);
      await measure(page, scenario, mbps, latency);
      await page.close();
    }
  }
} finally {
  await browser.close();
  server.close();
  fs.rmSync(dir, { recursive: true, force: true });
}
