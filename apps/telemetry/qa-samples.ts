// Test-only helpers. No host sampling, account keys, or network transport.
import {generateKeyPairSync,sign} from 'node:crypto';
import type {Sample} from '../dashboard/src/lib/machine.ts';

export function fixtureKey(){
  const {privateKey,publicKey}=generateKeyPairSync('ed25519');
  return {
    privateKey,
    publicHex:Buffer.from(publicKey.export({format:'jwk'}).x!,'base64url').toString('hex')
  };
}

export function envelope(row:object,key:ReturnType<typeof fixtureKey>,domain:'infra-agent-v1'|'infra-audit-v1'){
  const body=JSON.stringify(row);
  return JSON.stringify({body,signature:sign(null,Buffer.from(domain+'\n'+body),key.privateKey).toString('hex')});
}

export function syntheticVps(observed:number):Sample{
  return {schema:1,node:'vps',observed,cpu_bp:4150,memory_bytes:[4096,2048],
    root_bytes:[8192,4096],network_bps:[10,5],uptime_s:600};
}
