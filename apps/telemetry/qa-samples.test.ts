import assert from 'node:assert/strict';
import {createPublicKey,verify} from 'node:crypto';
import {test} from 'node:test';
import {SAMPLE_MAX,parseSample,reading} from '../dashboard/src/lib/machine.ts';
import {envelope,fixtureKey,largestV2,syntheticV2,syntheticVps} from './qa-samples.ts';

test('portable macOS QA fixture has machine schema v1 and a matching Ed25519 sample signature',()=>{
  const at=1_800_000_000;
  const row=syntheticVps(at);
  const key=fixtureKey();
  const {body,signature}=JSON.parse(envelope(row,key,'infra-agent-v1'));
  assert.deepEqual(parseSample(body,at),row);
  assert.equal(row.node,'vps');
  const pub=createPublicKey({format:'jwk',key:{kty:'OKP',crv:'Ed25519',
    x:Buffer.from(key.publicHex,'hex').toString('base64url')}});
  assert(verify(null,Buffer.from('infra-agent-v1\n'+body),pub,Buffer.from(signature,'hex')));
  assert(!verify(null,Buffer.from('infra-audit-v1\n'+body),pub,Buffer.from(signature,'hex')));
});

test('schema 1 and schema 2 are both accepted; malformed schema 2 is rejected',()=>{
  const at=1_800_000_000;
  const v1=syntheticVps(at),v2=syntheticV2('mac',at);
  assert.deepEqual(parseSample(JSON.stringify(v1),at),v1);
  assert.deepEqual(parseSample(JSON.stringify(v2),at),v2);
  const mac={...v2,psi_bp:null,temp_dc:null,mem_pressure:'warn',thermal:'serious',cpu_limit_pct:70};
  assert.deepEqual(parseSample(JSON.stringify(mac),at),mac);
  const nulls={...v2,load_x100:null,swap_bytes:null,psi_bp:null,temp_dc:null,mem_pressure:null,thermal:null,cpu_limit_pct:null};
  assert.deepEqual(parseSample(JSON.stringify(nulls),at),nulls);
  assert.deepEqual(reading(v1),{...v1,...nulls,...v1});
  assert.equal(reading(v1).schema,1);
  const {thermal:_,...missing}=v2;
  for(const bad of [{...v1,schema:2},{...v1,temp_dc:null},missing,{...v2,schema:3},
    {...v2,swap_bytes:[3,2]},{...v2,load_x100:[1,2]},{...v2,load_x100:[1.5,1,1]},{...v2,load_x100:[-1,1,1]},
    {...v2,psi_bp:{cpu:[1,2],memory:null,io:null}},{...v2,psi_bp:{cpu:null,memory:null}},
    {...v2,psi_bp:{cpu:null,memory:null,io:null,gpu:null}},{...v2,psi_bp:{cpu:[10001,0,0],memory:null,io:null}},
    {...v2,psi_bp:[1,2,3]},{...v2,temp_dc:1501},{...v2,temp_dc:-401},{...v2,temp_dc:64.6},
    {...v2,mem_pressure:'high'},{...v2,thermal:'hot'},{...v2,cpu_limit_pct:101},{...v2,node:'lab'}])
    assert.throws(()=>parseSample(JSON.stringify(bad),at),JSON.stringify(bad));
});

test('the largest schema 2 body fits the 1024-byte cap and the 1536-byte envelope',()=>{
  const at=1_800_000_000;
  const big=largestV2('thinkpad-e480',at);
  const body=JSON.stringify(big);
  assert.deepEqual(parseSample(body,at),big);
  assert(body.length<=SAMPLE_MAX,'body '+body.length);
  const wire=envelope(big,fixtureKey(),'infra-agent-v1');
  assert(Buffer.byteLength(wire)<=1536,'envelope '+Buffer.byteLength(wire));
  console.log(`largest schema 2 body ${body.length} B, envelope ${Buffer.byteLength(wire)} B`);
});
