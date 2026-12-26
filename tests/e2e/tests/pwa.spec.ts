import { installedTest as test, expect, goOffline } from "./fixtures";
import { installLibrary, waitControlled, waitReady } from "./helpers";

test("Application is installable where browser support allows", async ({ page, baseURL, context, server }) => {
  await installLibrary(page);
  await waitControlled(page);
  const scope = new URL(baseURL!).pathname; // /cast-iron/

  const href = await page.locator("link[rel=manifest]").getAttribute("href");
  expect(href).toBeTruthy();
  const manifestUrl = new URL(href!, page.url()).href;
  const response = await page.request.get(manifestUrl);
  expect(response.ok()).toBe(true);
  expect(response.headers()["content-type"]).toMatch(/manifest\+json|json/);
  const manifest = await response.json();
  expect(manifest.display).toBe("standalone");
  expect(manifest.name).toBeTruthy();

  // start_url, scope and id resolve inside /cast-iron/.
  for (const key of ["start_url", "scope", "id"] as const) {
    const resolved = new URL(manifest[key], manifestUrl);
    expect(resolved.pathname.startsWith(scope), `${key} -> ${resolved.pathname}`).toBe(true);
  }
  expect(new URL(manifest.scope, manifestUrl).pathname).toBe(scope);

  // Reload offline before decoding the document and manifest icons from the shell.
  await goOffline(context, server);
  await page.reload();
  await waitReady(page);
  // The offline indicator must leave the search button at the right edge of the header.
  const header = page.locator("header.app-header");
  await expect(header.locator(".offline-mark")).toBeVisible();
  const search = header.locator(".header-search-btn");
  await expect(search).toBeVisible();
  expect(await search.evaluate((button) => {
    const row = button.parentElement!;
    const right = row.getBoundingClientRect().right - parseFloat(getComputedStyle(row).paddingRight);
    return Math.abs(button.getBoundingClientRect().right - right);
  })).toBeLessThan(1);
  const icons: { url: string; size: number | null }[] = [];
  // The drawing has no size of its own; the PNG beside it is for browsers without SVG icons.
  for (const [link, size] of [
    ['link[rel="icon"][type="image/svg+xml"]', null],
    ['link[rel="icon"][type="image/png"]', 192],
    ['link[rel="apple-touch-icon"]', 180],
  ] as const) {
    icons.push({ url: await page.locator(link).evaluate((link: HTMLLinkElement) => link.href), size });
  }
  for (const [purpose, size] of [["any", 192], ["any", 512], ["maskable", 512]] as const) {
    const icon = manifest.icons.find((i: any) => i.sizes === `${size}x${size}` && i.type === "image/png" && i.purpose === purpose);
    expect(icon, `${size}px ${purpose} icon`).toBeTruthy();
    icons.push({ url: new URL(icon.src, manifestUrl).href, size });
  }
  for (const { url, size } of icons) {
    expect(url.startsWith(new URL(scope, page.url()).href), url).toBe(true);
    // An artwork change needs a new URL even if the filename and dimensions stay the same.
    const version = await page.evaluate(async (src) => {
      const response = await fetch(src);
      const digest = await crypto.subtle.digest("SHA-256", await response.arrayBuffer());
      return Array.from(new Uint8Array(digest, 0, 4), (b) => b.toString(16).padStart(2, "0")).join("");
    }, url);
    expect(new URL(url).searchParams.get("v"), url).toBe(version);
    const loaded = await page.evaluate(
      (src) =>
        new Promise<{ w: number; h: number }>((resolve, reject) => {
          const img = new Image();
          img.onload = () => resolve({ w: img.naturalWidth, h: img.naturalHeight });
          img.onerror = () => reject(new Error(`cannot load ${src}`));
          img.src = src;
        }),
      url,
    );
    if (size) expect(loaded).toEqual({ w: size, h: size });
    else expect(loaded.w, url).toBeGreaterThan(0);
  }

  // The service worker controls the page, with a scope that matches the manifest.
  const worker = await page.evaluate(async () => {
    const registration = await navigator.serviceWorker.ready;
    return { scope: new URL(registration.scope).pathname, controlled: !!navigator.serviceWorker.controller, state: registration.active?.state };
  });
  expect(worker).toEqual({ scope, controlled: true, state: "activated" });
  expect(await page.evaluate(() => window.isSecureContext)).toBe(true);
});
