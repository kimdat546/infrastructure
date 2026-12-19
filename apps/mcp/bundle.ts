// Node 24. Bundle the infra-mcp-dev release module next to its Wasm. Packaging only.
import {createRequire} from 'node:module';
import {resolve} from 'node:path';
import {copyFileSync, mkdirSync, statSync} from 'node:fs';
import assert from 'node:assert/strict';
const {rolldown}=createRequire(resolve('apps/dashboard/package.json'))('rolldown');
mkdirSync('target/mcp',{recursive:true});
const build=await rolldown({input:'apps/mcp/entry.ts',external:['./mcp.wasm'],platform:'neutral'});
try{await build.write({file:'target/mcp/worker.js',format:'es'});}finally{await build.close();}
const wasm='target/wasm32-unknown-unknown/release/infra_mcp_edge.wasm';
assert(statSync(wasm).size>0 && statSync(wasm).size<3*1024*1024);
copyFileSync(wasm,'target/mcp/mcp.wasm');
const imports=WebAssembly.Module.imports(new WebAssembly.Module((await import('node:fs')).readFileSync(wasm)));
assert.deepEqual(imports,[],'Wasm must not import host functions');
console.log('Bundled target/mcp/worker.js + mcp.wasm');
