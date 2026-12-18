// Node 24. Generate an importable module from the exact private SvelteKit artifact.
import { readdirSync, readFileSync, writeFileSync, lstatSync, copyFileSync, mkdirSync } from 'node:fs';
import { extname, join } from 'node:path';
import assert from 'node:assert/strict';
const root = 'apps/dashboard/build';
const out = 'target/edge';
const assets: Record<string, [string, string]> = Object.create(null);
let total = 0;
const add = (route: string, path: string, mime: string) => {
  const stat = lstatSync(path);
  assert(stat.isFile() && stat.size > 0 && stat.size <= 4*1024*1024);
  assert((total += stat.size) <= 32*1024*1024 && !(route in assets));
  const text = readFileSync(path, 'utf8');
  if (mime === 'text/html') {
    assert(text.includes('name="infra-build" content="private-read-only"'));
    assert(text.includes('http-equiv="content-security-policy"') && text.includes("script-src 'self' 'sha256-"));
    assert(!text.includes('unsafe-inline') && !text.includes('Synthetic preview only'));
  }
  assets[route] = [mime + '; charset=utf-8', text];
};
for (const path of ['/', '/compute/', '/machines/', '/projects/', '/network/', '/finops/', '/activity/', '/policies/']) {
  const dir = join(root, path);
  assert(lstatSync(dir).isDirectory());
  add(path, join(dir, 'index.html'), 'text/html');
}
const types: Record<string,string> = {'.js':'text/javascript','.css':'text/css','.json':'application/json'};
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
assert(Object.keys(assets).length <= 512 && Object.keys(assets).some(k=>k.endsWith('.js')));
mkdirSync(out,{recursive:true});
writeFileSync(out+'/assets.js','export default '+JSON.stringify(assets)+';\n');
copyFileSync('target/wasm32-unknown-unknown/release/infra_edge.wasm',out+'/api.wasm');
console.log('Packaged %d files, %d bytes',Object.keys(assets).length,total);
