// Dashboard service worker. Safety rules (runbooks/PRIVATE_DASHBOARD.md#install-as-an-app-pwa):
// - Cache only the data-free static shell: hashed build files, PWA icons, manifest and offline page.
// - Never cache /api/*, route HTML or any response that was redirected.
// - Navigations and API reads always go to the network so Cloudflare Access stays authoritative.
// - An Access redirect on an API read asks the page to do a full-page navigation (re-login).
// - Updates wait until the user accepts the in-page "new version" prompt (SKIP_WAITING).
import { self } from '$app/service-worker';
import { immutable, assets } from '$app/manifest';
import { version } from '$app/env';

const PREFIX = 'infra-shell-';
const CACHE = PREFIX + version;
const OFFLINE = '/offline.html';
const STATIC_SHELL = /^\/(?:icons\/[a-z0-9-]+\.png|manifest\.webmanifest|offline\.(?:html|css))$/;
const toPath = (path: string) => '/' + path.replace(/^\/+/, '');
const isPrivate = (path: string) => path === '/api' || path.startsWith('/api/');

const SHELL: ReadonlySet<string> = new Set(
  [...immutable.map(f => toPath(f.path)).filter(p => p.startsWith('/_app/immutable/')),
   ...assets.map(f => toPath(f.path)).filter(p => STATIC_SHELL.test(p))]
    .filter(p => !isPrivate(p) && !p.endsWith('/'))
);

async function precache() {
  const cache = await caches.open(CACHE);
  await Promise.all([...SHELL].map(async path => {
    // redirect: 'error' — an Access login redirect must never be stored as a shell file.
    const response = await fetch(path, { credentials: 'same-origin', redirect: 'error', cache: 'no-cache' });
    if (!response.ok || response.type !== 'basic' || response.redirected) throw Error('precache failed: ' + path);
    await cache.put(path, response);
  }));
}

self.addEventListener('install', event => {
  // No skipWaiting here: a waiting worker is activated only from the page prompt.
  event.waitUntil(precache());
});

self.addEventListener('activate', event => {
  event.waitUntil((async () => {
    for (const key of await caches.keys())
      if (key.startsWith(PREFIX) && key !== CACHE) await caches.delete(key);
    await self.clients.claim();
  })());
});

self.addEventListener('message', event => {
  const source = event.source;
  if (source && 'url' in source && new URL(source.url).origin === self.location.origin &&
      event.data && typeof event.data === 'object' && event.data.type === 'SKIP_WAITING') void self.skipWaiting();
});

const expired = () => new Response('{"error":"access_session_expired"}', {
  status: 401,
  headers: { 'content-type': 'application/json', 'cache-control': 'no-store' }
});

async function notifyExpired(clientId: string) {
  const targets = clientId ? [await self.clients.get(clientId)] : await self.clients.matchAll({ type: 'window' });
  for (const client of targets) client?.postMessage({ type: 'access-session-expired' });
}

async function api(event: FetchEvent): Promise<Response> {
  // Pass through unchanged except that a redirect (Access login) is observed instead of followed.
  const response = await fetch(new Request(event.request, { redirect: 'manual' }));
  if (response.type === 'opaqueredirect' || (response.status >= 300 && response.status < 400)) {
    await notifyExpired(event.clientId || event.resultingClientId);
    return expired();
  }
  return response;
}

async function navigate(request: Request): Promise<Response> {
  try {
    // Network only. An Access redirect is returned as-is and the browser follows it as a
    // full-page navigation, so sign-in happens inside the standalone app's own cookie jar.
    return await fetch(request);
  } catch {
    const offline = await caches.match(OFFLINE, { cacheName: CACHE });
    return offline ?? Response.error();
  }
}

async function shell(request: Request, path: string): Promise<Response> {
  const cached = await caches.match(path, { cacheName: CACHE });
  return cached ?? fetch(request);
}

self.addEventListener('fetch', event => {
  const request = event.request;
  if (request.method !== 'GET') return;
  const url = new URL(request.url);
  if (url.origin !== self.location.origin) return;
  // Navigations first (including a typed /api URL): never cached, Access redirects followed.
  if (request.mode === 'navigate') event.respondWith(navigate(request));
  else if (isPrivate(url.pathname)) event.respondWith(api(event));
  else if (!url.search && SHELL.has(url.pathname)) event.respondWith(shell(request, url.pathname));
});
