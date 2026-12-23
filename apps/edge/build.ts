// Node 24. Generate an importable module from the exact private SvelteKit artifact.
import { readdirSync, readFileSync, writeFileSync, lstatSync, copyFileSync, mkdirSync } from 'node:fs';
import { extname, join } from 'node:path';
import assert from 'node:assert/strict';
const root = 'apps/dashboard/build';
const out = 'target/edge';
const assets: Record<string, [string, string] | [string, string, 'base64']> = Object.create(null);
const binary = new Set(['image/png']);
let total = 0;
const add = (route: string, path: string, mime: string) => {
  const stat = lstatSync(path);
  assert(stat.isFile() && stat.size > 0 && stat.size <= 4*1024*1024);
  assert((total += stat.size) <= 32*1024*1024 && !(route in assets));
  if (binary.has(mime)) {
    const bytes = readFileSync(path);
    assert(bytes.subarray(0, 8).equals(Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a])));
    assets[route] = [mime, bytes.toString('base64'), 'base64'];
    return;
  }
  const text = readFileSync(path, 'utf8');
  if (route === '/offline.html') {
    // Static, data-free offline shell: no scripts, strict own CSP.
    assert(text.includes("content=\"default-src 'none'; style-src 'self'; img-src 'self'"));
    assert(!/<script/i.test(text) && !text.includes('unsafe-inline'));
  } else if (mime === 'text/html') {
    assert(text.includes('name="infra-build" content="private-read-only"'));
    assert(text.includes('http-equiv="content-security-policy"') && text.includes("script-src 'self' 'sha256-"));
    assert(!text.includes('unsafe-inline') && !text.includes('Synthetic preview only'));
  }
  assets[route] = [mime + '; charset=utf-8', text];
};
for (const path of ['/', '/machines/', '/resources/', '/finops/', '/activity/', '/compute/', '/projects/', '/network/', '/policies/']) {
  const dir = join(root, path);
  assert(lstatSync(dir).isDirectory());
  add(path, join(dir, 'index.html'), 'text/html');
}
const types: Record<string,string> = {'.js':'text/javascript','.css':'text/css','.json':'application/json','.png':'image/png'};
// PWA files (runbooks/PRIVATE_DASHBOARD.md#install-as-an-app-pwa).
add('/manifest.webmanifest', join(root, 'manifest.webmanifest'), 'application/manifest+json');
add('/service-worker.js', join(root, 'service-worker.js'), 'text/javascript');
add('/offline.html', join(root, 'offline.html'), 'text/html');
add('/offline.css', join(root, 'offline.css'), 'text/css');
function walk(path: string) {
  assert(path.split('/').length < 12 && lstatSync(join(root, path)).isDirectory());
  for (const entry of readdirSync(join(root, path), {withFileTypes:true})) {
    assert(/^[a-zA-Z0-9_-][a-zA-Z0-9_.-]{0,127}$/.test(entry.name));
    const url = path + '/' + entry.name;
    if (entry.isDirectory()) walk(url);
    else {
      const type = types[extname(entry.name)];
      assert(entry.isFile() && type);
      add(url, join(root, url), type);
    }
  }
}
walk('/_app');
walk('/icons');
assert(['/icons/icon-192.png','/icons/icon-512.png','/icons/maskable-512.png','/icons/apple-touch-icon.png'].every(p => p in assets));
assert(Object.keys(assets).length <= 512 && Object.keys(assets).some(k=>k.endsWith('.js')));
mkdirSync(out,{recursive:true});
writeFileSync(out+'/assets.js','export default '+JSON.stringify(assets)+';\n');
copyFileSync('target/wasm32-unknown-unknown/release/infra_edge.wasm',out+'/api.wasm');
console.log('Packaged %d files, %d bytes',Object.keys(assets).length,total);
