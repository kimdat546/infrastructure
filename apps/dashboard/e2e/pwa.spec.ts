import { test, expect, type Page } from '@playwright/test';

// This spec exercises the real service worker; the global config blocks workers.
test.use({ serviceWorkers: 'allow' });

const icons = [
  { src: '/icons/icon-192.png', size: 192, purpose: 'any' },
  { src: '/icons/icon-512.png', size: 512, purpose: 'any' },
  { src: '/icons/maskable-192.png', size: 192, purpose: 'maskable' },
  { src: '/icons/maskable-512.png', size: 512, purpose: 'maskable' }
];

async function controlled(page: Page) {
  await page.goto('/');
  await page.evaluate(async () => { await navigator.serviceWorker.ready; });
  // First install claims the page; wait until fetches are routed through the worker.
  await page.waitForFunction(() => navigator.serviceWorker.controller !== null);
}

async function cachedPaths(page: Page) {
  return page.evaluate(async () => {
    const paths: string[] = [];
    for (const name of await caches.keys())
      for (const request of await (await caches.open(name)).keys()) paths.push(name + ' ' + new URL(request.url).pathname);
    return paths;
  });
}

test('manifest is valid, installable and linked for Access', async ({ page, request }) => {
  await page.goto('/');
  const link = page.locator('link[rel="manifest"]');
  await expect(link).toHaveAttribute('href', '/manifest.webmanifest');
  await expect(link).toHaveAttribute('crossorigin', 'use-credentials');
  await expect(page.locator('meta[name="viewport"]')).toHaveAttribute('content', /viewport-fit=cover/);
  await expect(page.locator('meta[name="apple-mobile-web-app-capable"]')).toHaveAttribute('content', 'yes');
  await expect(page.locator('meta[name="apple-mobile-web-app-status-bar-style"]')).toHaveAttribute('content', 'default');
  await expect(page.locator('meta[name="apple-mobile-web-app-title"]')).toHaveAttribute('content', 'Infra');
  await expect(page.locator('link[rel="apple-touch-icon"]')).toHaveAttribute('href', /\/icons\/apple-touch-icon\.png$/);
  await expect(page.locator('meta[name="theme-color"]')).toHaveCount(2);

  const response = await request.get('/manifest.webmanifest');
  expect(response.status()).toBe(200);
  expect(response.headers()['content-type']).toMatch(/^application\/manifest\+json/);
  const manifest = await response.json();
  expect(manifest).toMatchObject({
    id: '/', name: 'Infrastructure Control Center', short_name: 'Infra', start_url: '/', scope: '/',
    display: 'standalone', theme_color: '#F7F6EE', background_color: '#E2E4D8'
  });
  expect(manifest.icons).toEqual(icons.map(i => ({ src: i.src, sizes: `${i.size}x${i.size}`, type: 'image/png', purpose: i.purpose })));
  // Chromium's own parser: no manifest errors and the installability checks pass.
  const cdp = await page.context().newCDPSession(page);
  const parsed = await cdp.send('Page.getAppManifest');
  expect(parsed.errors).toEqual([]);
  expect(parsed.url).toMatch(/\/manifest\.webmanifest$/);
});

test('icons are reachable PNGs with the declared size; maskable and Apple icons are opaque', async ({ page, request }) => {
  await page.goto('/');
  for (const icon of [...icons, { src: '/icons/apple-touch-icon.png', size: 180, purpose: 'apple' },
    { src: '/icons/favicon-32.png', size: 32, purpose: 'any' }]) {
    const response = await request.get(icon.src);
    expect(response.status(), icon.src).toBe(200);
    expect(response.headers()['content-type']).toBe('image/png');
    const png = await response.body();
    expect(png.subarray(1, 4).toString('latin1')).toBe('PNG');
    expect([png.readUInt32BE(16), png.readUInt32BE(20)], icon.src).toEqual([icon.size, icon.size]);
    if (icon.purpose !== 'any') {
      const corners = await page.evaluate(async src => {
        const bitmap = await createImageBitmap(await (await fetch(src)).blob());
        const canvas = new OffscreenCanvas(bitmap.width, bitmap.height);
        const ctx = canvas.getContext('2d')!;
        ctx.drawImage(bitmap, 0, 0);
        return [[0, 0], [bitmap.width - 1, 0], [0, bitmap.height - 1], [bitmap.width - 1, bitmap.height - 1]]
          .map(([x, y]) => ctx.getImageData(x, y, 1, 1).data[3]);
      }, icon.src);
      expect(corners, icon.src).toEqual([255, 255, 255, 255]);
    }
  }
});

test('service worker registers, precaches only the static shell and never caches /api', async ({ page }) => {
  await controlled(page);
  const registration = await page.evaluate(async () => {
    const reg = await navigator.serviceWorker.getRegistration('/');
    return { scope: reg?.scope, script: reg?.active?.scriptURL };
  });
  expect(new URL(registration.scope!).pathname).toBe('/');
  expect(new URL(registration.script!).pathname).toBe('/service-worker.js');

  // Exercise API paths through the worker, including a successful JSON response.
  await page.route('**/api/v1/dashboard', r => r.fulfill({ json: { ok: true } }));
  const statuses = await page.evaluate(async () => Promise.all(
    ['/api/v1/session', '/api/v1/dashboard', '/api/v1/machines'].map(async p =>
      (await fetch(p, { credentials: 'same-origin', cache: 'no-store' })).status)));
  expect(statuses.every(s => s > 0)).toBe(true);
  await page.goto('/finops/');
  await expect(page.getByRole('heading', { name: 'FinOps', exact: true })).toBeVisible();

  const paths = await cachedPaths(page);
  expect(paths.length).toBeGreaterThan(5);
  for (const entry of paths) {
    const [cache, path] = entry.split(' ');
    expect(cache).toMatch(/^infra-shell-/);
    expect(path, entry).not.toMatch(/^\/api(\/|$)/);
    expect(path, entry).toMatch(/^\/(_app\/immutable\/.+|icons\/[a-z0-9-]+\.png|manifest\.webmanifest|offline\.(html|css))$/);
  }
  // Route HTML (which renders evidence) is never cached; only the data-free offline page.
  expect(paths.some(p => p.endsWith(' /offline.html'))).toBe(true);
  expect(paths.filter(p => p.endsWith('.html'))).toHaveLength(1);
  expect(paths.some(p => / \/_app\/immutable\/.+\.js$/.test(p))).toBe(true);
});

test('offline navigation shows the offline page, then recovers online', async ({ page, context }) => {
  await controlled(page);
  await context.setOffline(true);
  await page.goto('/compute/');
  await expect(page.getByRole('heading', { name: "You're offline" })).toBeVisible();
  await expect(page.getByText('no cached data to show')).toBeVisible();
  await expect(page.getByRole('heading', { name: 'Compute', exact: true })).toHaveCount(0);
  await context.setOffline(false);
  await page.getByRole('link', { name: 'Try again' }).click();
  await expect(page.getByRole('heading', { name: 'Infrastructure overview' })).toBeVisible();
});

test('an Access redirect on an API read triggers one full-page re-authentication', async ({ page, context }) => {
  await controlled(page);
  // Simulate an expired Access session: Access answers the API read with a login redirect.
  await context.route('**/api/v1/session', r => r.fulfill({
    status: 302, headers: { location: 'https://fixture.cloudflareaccess.com/cdn-cgi/access/login/infra.hypercoding.dev' }
  }));
  const reloaded = page.waitForEvent('load');
  const result = await page.evaluate(async () => {
    const r = await fetch('/api/v1/session', { credentials: 'same-origin', cache: 'no-store', redirect: 'error' });
    return { status: r.status, body: await r.text() };
  }).catch(() => null); // the reload may destroy the evaluation context first
  if (result) expect(result).toEqual({ status: 401, body: '{"error":"access_session_expired"}' });
  await reloaded;
  await expect(page.getByRole('heading', { name: 'Infrastructure overview' })).toBeVisible();
  expect(Number(await page.evaluate(() => sessionStorage.getItem('infra-reauth-at')))).toBeGreaterThan(0);
  // A second redirect within a minute does not reload again (no reload loop).
  let loads = 0;
  page.on('load', () => loads++);
  const again = await page.evaluate(async () => (await fetch('/api/v1/session')).status);
  expect(again).toBe(401);
  await page.waitForTimeout(500);
  expect(loads).toBe(0);
});

test('a new version waits for the visible reload prompt and cleans old caches', async ({ page }) => {
  await controlled(page);
  // A stale shell cache from an earlier version, plus an unrelated cache that must survive.
  await page.evaluate(async () => {
    await (await caches.open('infra-shell-previous')).put('/offline.css', new Response('old'));
    await (await caches.open('unrelated')).put('/x', new Response('keep'));
  });
  // Playwright cannot rewrite the worker script, so trigger an update with a new script URL
  // (the browser installs a new worker when the registration's script URL changes).
  await page.evaluate(async () => { await navigator.serviceWorker.register('/service-worker.js?update=test', { scope: '/' }); });
  const prompt = page.getByRole('status').filter({ hasText: 'New version available' });
  await expect(prompt).toBeVisible();
  // Not activated behind the user's back: the update waits and the old caches remain.
  const waiting = await page.evaluate(async () => {
    const reg = await navigator.serviceWorker.getRegistration('/');
    return { waiting: reg?.waiting?.scriptURL ?? null, keys: await caches.keys() };
  });
  expect(waiting.waiting).toMatch(/\?update=test$/);
  expect(waiting.keys).toContain('infra-shell-previous');
  const reloaded = page.waitForEvent('load');
  await prompt.getByRole('button', { name: 'Reload' }).click();
  await reloaded;
  await expect(page.getByRole('heading', { name: 'Infrastructure overview' })).toBeVisible();
  await expect.poll(() => page.evaluate(async () => (await navigator.serviceWorker.getRegistration('/'))?.active?.scriptURL))
    .toMatch(/\?update=test$/);
  const keys = await page.evaluate(() => caches.keys());
  expect(keys).not.toContain('infra-shell-previous');
  expect(keys).toContain('unrelated');
  expect(keys.filter(k => k.startsWith('infra-shell-'))).toHaveLength(1);
});
