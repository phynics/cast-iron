// One `dist/` runs at the root of a host, at the GitHub Pages project path and in a deeper folder
// (#1047). Each folder gets a server of its own, so also an origin of its own: two copies on one
// origin would share one library.
import { test as base, expect, DIST, ServerControl } from "./fixtures";
import { corpusEntry, installLibrary, searchFor, hitTitles, waitControlled, waitReady } from "./helpers";

const spell = corpusEntry("spell", "Fireball");

for (const prefix of ["/", "/cast-iron/", "/tools/pf/"]) {
  base(`The same build installs, opens offline and searches at ${prefix}`, async ({ playwright, browserName, guard }) => {
    const { startServer } = await import("../server.mjs");
    const { server, port } = await startServer({ dist: DIST, port: 0, prefix });
    const origin = `http://127.0.0.1:${port}`;
    const control = new ServerControl(origin);
    const browser = await playwright[browserName].launch();
    try {
      const context = await browser.newContext({ baseURL: origin + prefix, serviceWorkers: "allow" });
      guard.watch(context);
      const page = await context.newPage();
      // A reader can leave out the last slash. The server sends that address to the folder.
      if (prefix !== "/") {
        await page.goto(origin + prefix.slice(0, -1));
        expect(new URL(page.url()).pathname).toBe(prefix);
        // Let the app start: to leave while it loads is a page error in WebKit.
        await expect(page.getByRole("button", { name: "Download", exact: true })).toBeVisible({ timeout: 90_000 });
      }
      await installLibrary(page);
      await waitControlled(page);
      expect(await page.evaluate(async () => (await navigator.serviceWorker.ready).scope)).toBe(origin + prefix);
      const manifest = await page.locator("link[rel=manifest]").evaluate((link: HTMLLinkElement) => link.href);
      expect(manifest).toBe(`${origin}${prefix}manifest.webmanifest`);

      // WebKit cannot go offline here (it then fails the navigation before the worker sees it), so
      // it only loses its server. Chromium loses both its network and the server.
      await control.refuse(true);
      if (browserName !== "webkit") await context.setOffline(true);
      await control.clearLog();
      await page.reload();
      await waitReady(page);
      await page.goto(`#/entry/${spell.id}`);
      await expect(page.getByRole("heading", { level: 1, name: spell.title })).toBeVisible();
      await searchFor(page, spell.title);
      expect((await hitTitles(page))[0]).toBe(spell.title);
      // Only the worker's own update check may reach for the server.
      expect((await control.requests()).filter((p) => !p.includes("sw.js"))).toEqual([]);

      // An address below the folder is answered by the worker. The files that the page names are
      // relative, so it goes to the folder first and keeps the screen.
      await page.goto(`${origin}${prefix}no/such/page#/entry/${spell.id}`);
      await expect(page.getByRole("heading", { level: 1, name: spell.title })).toBeVisible();
      expect(new URL(page.url()).pathname).toBe(prefix);
    } finally {
      await browser.close();
      server.closeAllConnections();
      await new Promise((resolve) => server.close(resolve));
    }
  });
}
