// Test-only helpers. No host sampling, account keys, or network transport.
import {generateKeyPairSync,sign} from 'node:crypto';
import type {Host,Sample,SampleV2} from '../dashboard/src/lib/machine.ts';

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

/** Schema 2 with Linux-style overload signals (values match the agent's Linux fixtures). */
export function syntheticV2(node:Host,observed:number):SampleV2{
  return {...syntheticVps(observed),schema:2,node,load_x100:[352,287,240],swap_bytes:[1048576,2097152],
    psi_bp:{cpu:[1234,875,512],memory:[4210,3001,1500,1050,700,325],io:null},temp_dc:646,
    mem_pressure:null,thermal:null,cpu_limit_pct:null};
}
/** Largest body the schema allows: every number at its bound, longest strings. Used for the size cap. */
export function largestV2(node:Host,observed:number):SampleV2{
  const big=Number.MAX_SAFE_INTEGER;
  return {schema:2,node,observed,cpu_bp:10000,memory_bytes:[big,big],root_bytes:[big,big],network_bps:[big,big],
    uptime_s:observed,load_x100:[100_000_000,100_000_000,100_000_000],swap_bytes:[big,big],
    psi_bp:{cpu:[10000,10000,10000],memory:Array(6).fill(10000),io:Array(6).fill(10000)},temp_dc:-400,
    mem_pressure:'critical',thermal:'critical',cpu_limit_pct:100};
}
