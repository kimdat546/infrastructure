import assert from 'node:assert/strict';
import {createPublicKey,verify} from 'node:crypto';
import {test} from 'node:test';
import {parseSample} from '../dashboard/src/lib/machine.ts';
import {envelope,fixtureKey,syntheticVps} from './qa-samples.ts';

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
