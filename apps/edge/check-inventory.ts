// Preflight only. Read one compact aggregate from stdin. Do not log the input.
import { readFileSync } from 'node:fs';
import { preflight } from './sync/preflight.ts';

async function check() {
  let raw='';
  for await (const part of process.stdin) {
    raw+=part;
    if(raw.length>8192) throw Error();
  }
  await preflight(JSON.parse(raw),readFileSync('target/edge/api.wasm'));
  console.log('Inventory accepted for all supported clients');
}
check().catch(()=>{
  console.error('Inventory rejected. Keep the last verified version.');
  process.exitCode=1;
});
