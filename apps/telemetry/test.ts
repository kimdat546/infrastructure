import {createRequire} from 'node:module';
import {randomBytes,generateKeyPairSync,sign} from 'node:crypto';
import {readFileSync} from 'node:fs';
import {spawnSync} from 'node:child_process';
import assert from 'node:assert/strict';
import {resolve} from 'node:path';
const {Miniflare}=createRequire(import.meta.url)('miniflare');
const root=resolve('target/telemetry');
const input=randomBytes(32).toString('hex');
function agent(...args:string[]){
  const result=spawnSync('target/debug/infra-agent',args,{input,encoding:'utf8',timeout:5000});
  assert.equal(result.status,0);
  return result.stdout.trim();
}
const pub=agent('public-key');
const {privateKey,publicKey}=generateKeyPairSync('ed25519');
const pub2=Buffer.from(publicKey.export({format:'jwk'}).x!,'base64url').toString('hex');
const mf=new Miniflare({host:'127.0.0.1',compatibilityDate:'2026-07-30',
  modulesRoot:root,modules:[{type:'ESModule',path:root+'/receiver.js'}],
  d1Databases:['MACHINES'],bindings:{VPS_KEY:pub,THINKPAD_KEY:pub2}});
const url='https://telemetry.hypercoding.dev/v1/samples';
const now=Math.floor(Date.now()/1000);
try{
  const db=await mf.getD1Database('MACHINES');
  await db.prepare(readFileSync('apps/telemetry/schema.sql','utf8')).run();
  for(const name of ['audit','audit-index'])await db.prepare(readFileSync('apps/telemetry/'+name+'.sql','utf8')).run();
  const event={action:'rollback',node:'thinkpad-e480',code:'recovered',trace:'c'.repeat(32),observed:now-5,sent:now,version:2,target:1,elapsed_ms:1550};

  const gateway=await mf.getWorker();
  const send=async(body:string,path=url,headers={})=>(await gateway.fetch(path,{method:'POST',body,headers:{'content-type':'application/json',...headers}})).status;
  const raw=agent('signed-sample','vps');
  const encode=(row:object)=>{
    const body=JSON.stringify(row);
    return JSON.stringify({body,signature:sign(null,Buffer.from('infra-agent-v1\n'+body),privateKey).toString('hex')});
  };
  const data={...JSON.parse(JSON.parse(raw).body),node:'thinkpad-e480',observed:now};
  assert.equal((await gateway.fetch(url)).status,403);
  assert.equal(await send(raw,url+'?x'),403);
  assert.equal(await send(raw,url,{origin:'https://example.org'}),403);
  assert.equal(await send('a'.repeat(1600)),400);
  assert.equal(await send(raw.replace('vps','mac')),403);
  assert.equal(await send(encode({...data,node:'vps'})),403);
  assert.equal(await send(encode({...data,node:'lab'})),400);
  for(const fields of [{ip:'private'},{observed:now-700},{observed:now+120},{cpu_bp:10001},{memory_bytes:[100,101]},{network_bps:[-1,0]}])
    assert.equal(await send(encode({...data,...fields})),400);
  assert.equal((await db.prepare('SELECT count(*) AS n FROM latest_samples').first()).n,0);
  assert.equal(await send(raw),204);
  assert.equal(await send(raw),409);
  assert.equal(await send(encode({...data,observed:now-120})),204);
  assert.equal(await send(encode({...data,observed:now-121})),409);
  assert.equal(await send(encode(data)),204);
  assert.equal(await send(encode({...data,observed:now+1})),409);
  assert.equal((await db.prepare('SELECT count(*) AS n FROM latest_samples').first()).n,2);
  const endpoint='https://telemetry.hypercoding.dev/v1/audit';
  const signed=(row:object)=>{
    const body=JSON.stringify(row);
    return JSON.stringify({body,signature:sign(null,Buffer.from('infra-audit-v1\n'+body),privateKey).toString('hex')});
  };
  assert.equal((await gateway.fetch('https://telemetry.hypercoding.dev/v1/stable/thinkpad-e480')).status,204);
  assert.equal(await send(encode(event),endpoint),403);
  assert.equal(await send(signed({...event,token:'no'}),endpoint),400);
  assert.equal(await send(signed({...event,node:'vps'}),endpoint),403);
  assert.equal(await send(signed({...event,sent:now-900,observed:now-950}),endpoint),400);
  assert.equal(await send(signed(event),endpoint),204);
  assert.equal(await send(signed(event),endpoint),204);
  assert.equal((await db.prepare('SELECT count(*) AS n FROM agent_audit').first()).n,1);
  console.log('Local signed agent → workerd → isolated D1 passed, including rejection and replay checks');
}finally{await mf.dispose();}
