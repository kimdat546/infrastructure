// Run from apps/dashboard with Node 24 after building infra-api and the private site.
// Only the edge is simulated. All responses, including static bytes, come from Rust.
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { generateKeyPairSync, sign } from 'node:crypto';
import { once } from 'node:events';
import { mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { request, type OutgoingHttpHeaders } from 'node:http';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { chromium, expect } from '@playwright/test';

const host = 'infra.hypercoding.dev';
const origin = 'https://' + host;
const assertion = 'cf-access-jwt-assertion';
const issuer = 'https://fixture.cloudflareaccess.com';
const audience = 'a'.repeat(64);
const owner = 'fixture@example.test';
const now = Math.floor(Date.now() / 1000);
const { publicKey, privateKey } = generateKeyPairSync('rsa', { modulusLength: 2048 });
const kid = 'ephemeral';
const encode = (v: object) => Buffer.from(JSON.stringify(v)).toString('base64url');
function issue(overrides: object = {}) {
  const claims = { iss: issuer, aud: [audience], type: 'app', email: owner, sub: 'test-owner',
    iat: now, nbf: now, exp: now + 600, ...overrides };
  const input = encode({ alg: 'RS256', typ: 'JWT', kid }) + '.' + encode(claims);
  return input + '.' + sign('RSA-SHA256', Buffer.from(input), privateKey).toString('base64url');
}
const token = issue();
function send(path: string, headers: OutgoingHttpHeaders = {}, method = 'GET') {
  const outgoing: OutgoingHttpHeaders = { host, [assertion]: token, ...headers };
  if (outgoing[assertion] === '') delete outgoing[assertion];
  const req = request({ hostname: '127.0.0.1', port: 8787, method, path, agent: false,
    headers: outgoing });
  req.setTimeout(4000, () => req.destroy(new Error('loopback timeout')));
  const reply = once(req, 'response');
  req.end();
  return reply.then(async ([res]) => {
    const chunks: Buffer[] = [];
    for await (const chunk of res) chunks.push(chunk);
    // The service worker script is revalidated (no-cache); everything else is never stored.
    assert.match(res.headers['cache-control'], path === '/service-worker.js' ? /^private, no-cache$/ : /no-store/);
    assert.equal(res.headers['x-content-type-options'], 'nosniff');
    return { status: res.statusCode as number, headers: res.headers as Record<string, string>,
      body: Buffer.concat(chunks) };
  });
}

const names = ['Overview', 'Machines', 'Resources', 'FinOps', 'Activity'];
const legacy = new Map([
  ['/compute/', '/resources/'], ['/projects/', '/resources/'],
  ['/network/', '/resources/'], ['/policies/', '/']
]);
const pathFor = (name: string) => name === 'Overview' ? '/' : '/' + name.toLowerCase() + '/';
async function checkHttp() {
  const files = readdirSync('build/_app', { recursive: true, withFileTypes: true })
    .filter(f => f.isFile()).map(f => join(f.parentPath, f.name).slice('build'.length));
  assert(files.some(p => p.endsWith('.js')) && files.some(p => p.endsWith('.css')));
  const routes = names.map(pathFor);
  const expired = issue({ iat: now - 600, nbf: now - 600, exp: now - 10 });
  const forged = token.split('.').slice(0, 2).join('.') + '.' + issue({ sub: 'another' }).split('.')[2];
  for (const path of [...routes, ...legacy.keys(), files.find(p => p.endsWith('.js'))!, '/api/v1/dashboard']) {
    for (const value of ['', forged, expired, issue({ email: 'other@example.test' }),
      issue({ aud: ['b'.repeat(64)] }), [token, token]]) {
      assert.equal((await send(path, { [assertion]: value })).status, 401);
    }
    assert.equal((await send(path, { host: 'wrong.test' })).status, 403);
    assert.equal((await send(path, { origin: 'https://wrong.test' })).status, 403);
    assert.equal((await send(path, {}, 'POST')).status, 405);
    assert.equal((await send(path + '?extra=1')).status, 400);
  }
  for (const path of ['/api/v1/unknown', '/%2e%2e/', '/../', '/index.html', '/_app/missing.js']) {
    assert.equal((await send(path)).status, 404);
  }
  const pwa = ['/manifest.webmanifest', '/service-worker.js', '/offline.html', '/offline.css',
    ...readdirSync('build/icons').map(name => '/icons/' + name)];
  for (const path of [...routes, ...legacy.keys(), ...files, ...pwa]) {
    const r = await send(path);
    assert.equal(r.status, 200, path);
    const mime = path.endsWith('/') || path.endsWith('.html') ? 'text/html' : path.endsWith('.js') ? 'text/javascript'
      : path.endsWith('.css') ? 'text/css' : path.endsWith('.json') ? 'application/json'
      : path.endsWith('.png') ? 'image/png' : path.endsWith('.webmanifest') ? 'application/manifest+json' : undefined;
    if (mime) assert.equal(r.headers['content-type'].split(';')[0], mime, path);
    assert.match(r.headers['content-security-policy'], /frame-ancestors 'none'/);
    if (path.endsWith('/')) assert.match(r.headers['content-security-policy'], /worker-src 'self'; manifest-src 'self'/);
    if (path === '/service-worker.js') assert.match(r.headers['content-security-policy'], /^default-src 'none'; connect-src 'self'/);
    assert(r.body.equals(readFileSync('build' + path + (path.endsWith('/') ? 'index.html' : ''))), path);
  }
  const session = await send('/api/v1/session');
  assert.equal(JSON.parse(session.body.toString()).read_only, true);
  const data = JSON.parse((await send('/api/v1/dashboard')).body.toString());
  assert.equal(data.sections.length, 8); // Native v1 wire contract is not the private navigation.
  assert.equal(data.policy.actual_invoice_usd, null);
  assert.equal(data.policy.new_jobs_allowed, false);
  console.log('Signed HTTP passed for 5 pages, 4 legacy shells, %d assets and 2 endpoints', files.length);
}

async function checkBrowser() {
  const browser = await chromium.launch();
  try {
    const page = await browser.newPage({ serviceWorkers: 'block' });
    const errors: string[] = [];
    page.on('pageerror', e => errors.push(e.message));
    page.on('console', m => { if (m.type() === 'error') errors.push(m.text()); });
    let authenticated = true;
    const apiReads = new Set<string>();
    await page.route('**/*', async route => {
      const req = route.request();
      const url = new URL(req.url());
      if (url.origin !== origin || req.method() !== 'GET') {
        errors.push('unexpected destination or method');
        return route.abort();
      }
      if (url.pathname.startsWith('/api/v1/')) apiReads.add(url.pathname);
      const headers: OutgoingHttpHeaders = {};
      if (req.headers().origin) headers.origin = req.headers().origin;
      if (!authenticated) headers[assertion] = '';
      const result = await send(url.pathname + url.search, headers);
      if (result.status !== 200 && authenticated) errors.push(url.pathname + ' ' + result.status);
      await route.fulfill(result);
    });
    await page.goto(origin + '/finops/');
    await expect(page.getByText('Authenticated read-only API')).toBeVisible();
    await page.getByRole('combobox', { name: 'Theme' }).selectOption('dark');
    await expect(page.locator('html')).toHaveAttribute('data-theme', 'dark');
    await page.keyboard.press('Control+k');
    await page.getByRole('dialog').getByRole('button', { name: 'Overview' }).click();
    await expect(page.getByRole('navigation').getByRole('link')).toHaveCount(names.length);
    for (const name of names) {
      await page.getByRole('navigation').getByRole('link', { name, exact: true }).click();
      await expect(page).toHaveURL(origin + pathFor(name));
      await expect(page.getByRole('heading', { name, exact: true })).toBeVisible();
      await expect(page.getByText('No provider records loaded')).toBeVisible();
      await expect(page.getByText('Synthetic preview only')).toHaveCount(0);
    }
    for (const [oldPath, target] of legacy) {
      // A pasted bookmark must pass the same signed origin, then navigate to its replacement.
      await page.goto(origin + oldPath);
      await expect(page).toHaveURL(origin + target);
      await expect(page.getByRole('heading', { name: target === '/' ? 'Overview' : 'Resources', exact: true })).toBeVisible();
      await expect(page.getByText('No provider records loaded')).toBeVisible();
    }
    await expect(page.locator('#svelte-announcer')).toHaveCSS('width', '1px');
    await page.setViewportSize({ width: 390, height: 844 });
    await page.reload();
    await expect(page.getByText('Authenticated read-only API')).toBeVisible();
    assert(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth));
    await expect(page.locator('html')).toHaveAttribute('data-theme', 'dark');
    assert.deepEqual(errors, []);
    assert.deepEqual([...apiReads], ['/api/v1/dashboard'], 'native v1 has no supplementary evidence endpoints');
    authenticated = false;
    await page.getByRole('button', { name: 'Refresh evidence' }).click();
    await expect(page.getByRole('alert')).toContainText('Access denied');
    await expect(page.getByText('No provider records loaded')).toHaveCount(0);
    console.log('Chromium %s signed navigation and session denial passed', browser.version());
  } finally {
    await browser.close();
  }
}

const temp = mkdtempSync(join(tmpdir(), 'infra-test-'));
try {
  const jwks = join(temp, 'jwks.json');
  writeFileSync(jwks, JSON.stringify({ keys: [{ ...publicKey.export({ format: 'jwk' }), kid }] }));
  const child = spawn(resolve('../../target/debug/infra-api'), ['--local-read-only'], {
    env: { INFRA_ACCESS_ISSUER: issuer, INFRA_ACCESS_AUDIENCE: audience,
      INFRA_ACCESS_OWNER_EMAIL: owner, INFRA_ACCESS_JWKS_FILE: jwks,
      INFRA_ACCESS_JWKS_EXPIRES_UNIX: String(now + 600), INFRA_PRIVATE_ASSETS_DIR: resolve('build') },
    stdio: ['ignore', 'ignore', 'pipe']
  });
  const closed = once(child, 'close');
  try {
    const [line] = await Promise.race([once(child.stderr, 'data', { signal: AbortSignal.timeout(5000) }),
      closed.then(() => { throw Error('Rust origin failed to start'); })]);
    assert.match(line.toString(), /Read-only API listening on loopback:8787/);
    await checkHttp();
    await checkBrowser();
  } finally {
    child.kill();
    await closed;
  }
} finally {
  rmSync(temp, { recursive: true, force: true });
}
