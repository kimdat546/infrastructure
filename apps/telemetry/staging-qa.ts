// Exercise the release manifest against the real compiled receiver, locally (no network).
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {resolve} from 'node:path';

const receiver=(await import(resolve('target/telemetry/receiver.js'))).default;
const {targets}=JSON.parse(readFileSync('deploy/release/targets.json','utf8'));
const stage=targets.find((t:{name:string})=>t.name==='telemetry-staging');
assert.deepEqual(stage.required_bindings,[]);
assert.deepEqual(stage.optional_bindings,[]);
assert.deepEqual(stage.checks.map((c:{method:string,path:string})=>c.method+' '+c.path).sort(),
  ['GET /','GET /v1/samples','GET /v1/stable/thinkpad-e480','POST /v1/audit','POST /v1/samples']);
for (const check of stage.checks) {
  assert.deepEqual(check.expect_status,[403]);
  assert.equal(check.body_equals,'');
  assert.equal(check.cache_control_contains,'no-store');
  const request=new Request('https://infra-telemetry-staging.fixture.workers.dev'+check.path,
    {method:check.method,headers:check.headers,body:check.body});
  const response=await receiver.fetch(request,{},{});
  assert.equal(response.status,403,check.name);
  assert.deepEqual([...response.headers],[['cache-control','no-store']],check.name);
  assert.equal((await response.arrayBuffer()).byteLength,0,check.name);
}
console.log('PASS: 5 telemetry-staging release probes against compiled receiver with empty env');
