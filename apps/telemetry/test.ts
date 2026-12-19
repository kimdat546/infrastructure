import {randomBytes} from 'node:crypto';
import {accessSync,constants,readFileSync} from 'node:fs';
import {spawnSync} from 'node:child_process';
import assert from 'node:assert/strict';
import {resolve} from 'node:path';
import {loadMiniflare} from '../edge/miniflare-qa.ts';
import {envelope,fixtureKey,syntheticVps} from './qa-samples.ts';
const {Miniflare}=loadMiniflare();
const linux=process.platform==='linux';
assert(linux || process.platform==='darwin','offline telemetry QA supports Linux or macOS');
if (linux) {
  for (const path of ['/proc/stat','/proc/meminfo','/proc/net/dev','/proc/uptime'])
    accessSync(path,constants.R_OK);
} else {
  console.log('NOT RUN: native Linux VPS /proc sampling and Rust-agent signature; using an invented receiver fixture on macOS');
}
const root=resolve('target/telemetry');
const input=randomBytes(32).toString('hex');
function agent(...args:string[]){
  const result=spawnSync('target/debug/infra-agent',args,{input,encoding:'utf8',timeout:5000,env:{}});
  assert.equal(result.status,0,'native Linux VPS agent failed: '+args[0]);
  return result.stdout.trim();
}
const thinkpad=fixtureKey();
const fixtureVps=linux?null:fixtureKey();
const pub=fixtureVps?fixtureVps.publicHex:agent('public-key');
const mf=new Miniflare({host:'127.0.0.1',compatibilityDate:'2026-07-30',
  modulesRoot:root,modules:[{type:'ESModule',path:root+'/receiver.js'}],
  d1Databases:['MACHINES'],bindings:{VPS_KEY:pub,THINKPAD_KEY:thinkpad.publicHex}});
const url='https://telemetry.hypercoding.dev/v1/samples';
const now=Math.floor(Date.now()/1000);
try{
  const db=await mf.getD1Database('MACHINES');
  await db.prepare(readFileSync('apps/telemetry/schema.sql','utf8')).run();
  for(const name of ['audit','audit-index','history','retention-meta'])await db.prepare(readFileSync('apps/telemetry/'+name+'.sql','utf8')).run();
  // Expired and retained rows; the first accepted signed request prunes in waitUntil.
  const day=86400;
  const seedSample=(t:number)=>db.prepare('INSERT INTO sample_history(node,observed,cpu_bp) VALUES(?,?,?)').bind('mac',t,1).run();
  const seedAudit=(t:number,c:string)=>db.prepare('INSERT INTO agent_audit(node,trace,received,payload) VALUES(?,?,?,?)')
    .bind('vps',c.repeat(32),t,JSON.stringify({node:'vps',trace:c.repeat(32)})).run();
  await seedSample(now-31*day);await seedSample(now-29*day);
  await seedAudit(now-91*day,'a');await seedAudit(now-89*day,'b');
  const count=async(sql:string)=>(await db.prepare(sql).first()).n;
  async function eventually(check:()=>Promise<boolean>){
    for(let i=0;i<100;i++){if(await check())return;await new Promise(r=>setTimeout(r,20));}
    assert.fail('waitUntil prune did not finish');
  }
  const event={action:'rollback',node:'thinkpad-e480',code:'recovered',trace:'c'.repeat(32),observed:now-5,sent:now,version:2,target:1,elapsed_ms:1550};

  const gateway=await mf.getWorker();
  const send=async(body:string,path=url,headers={})=>(await gateway.fetch(path,{method:'POST',body,headers:{'content-type':'application/json',...headers}})).status;
  const raw=fixtureVps
    ? envelope(syntheticVps(now),fixtureVps,'infra-agent-v1')
    : agent('signed-sample','vps');
  const encode=(row:object)=>envelope(row,thinkpad,'infra-agent-v1');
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
  assert.equal(await count('SELECT count(*) AS n FROM telemetry_meta'),0,'unsigned or invalid requests never claim a prune');
  assert.equal(await send(raw),204);
  await eventually(async()=>await count("SELECT count(*) AS n FROM sample_history WHERE node='mac'")===1&&
    await count('SELECT count(*) AS n FROM agent_audit')===1);
  assert.equal(await count("SELECT count(*) AS n FROM sample_history WHERE node='mac' AND observed="+(now-29*day)),1);
  assert.equal(await count("SELECT count(*) AS n FROM agent_audit WHERE trace='"+'b'.repeat(32)+"'"),1);
  const claimed=await count("SELECT value AS n FROM telemetry_meta WHERE key='last_prune'");
  assert(claimed>=now&&claimed<=now+5);
  await seedSample(now-40*day);
  assert.equal(await send(raw),409);
  assert.equal(await send(encode({...data,observed:now-120})),204);
  assert.equal(await send(encode({...data,observed:now-121})),409);
  assert.equal(await send(encode(data)),204);
  assert.equal(await send(encode({...data,observed:now+1})),409);
  assert.equal((await db.prepare('SELECT count(*) AS n FROM latest_samples').first()).n,2);
  // One history row per accepted sample; 409 responses add none. Linux uses the agent's own clock.
  const vps=JSON.parse(JSON.parse(raw).body);
  assert.deepEqual((await db.prepare("SELECT node,observed FROM sample_history WHERE node<>'mac' ORDER BY node,observed").all()).results,
    [{node:'thinkpad-e480',observed:now-120},{node:'thinkpad-e480',observed:now},{node:'vps',observed:vps.observed}]);
  assert.deepEqual(await db.prepare("SELECT cpu_bp,memory_total,memory_available,root_total,root_available,rx_bps,tx_bps,uptime_s FROM sample_history WHERE node='vps'").first(),
    {cpu_bp:vps.cpu_bp,memory_total:vps.memory_bytes?.[0]??null,memory_available:vps.memory_bytes?.[1]??null,
      root_total:vps.root_bytes?.[0]??null,root_available:vps.root_bytes?.[1]??null,
      rx_bps:vps.network_bps?.[0]??null,tx_bps:vps.network_bps?.[1]??null,uptime_s:vps.uptime_s});
  await new Promise(r=>setTimeout(r,100));
  assert.equal(await count('SELECT count(*) AS n FROM sample_history WHERE observed='+(now-40*day)),1,'second prune within the hour is skipped');
  const endpoint='https://telemetry.hypercoding.dev/v1/audit';
  const signed=(row:object)=>envelope(row,thinkpad,'infra-audit-v1');
  assert.equal((await gateway.fetch('https://telemetry.hypercoding.dev/v1/stable/thinkpad-e480')).status,204);
  assert.equal(await send(encode(event),endpoint),403);
  assert.equal(await send(signed({...event,token:'no'}),endpoint),400);
  assert.equal(await send(signed({...event,node:'vps'}),endpoint),403);
  assert.equal(await send(signed({...event,sent:now-900,observed:now-950}),endpoint),400);
  assert.equal(await send(signed(event),endpoint),204);
  assert.equal(await send(signed(event),endpoint),204);
  assert.equal((await db.prepare('SELECT count(*) AS n FROM agent_audit').first()).n,2);
  console.log(linux
    ? 'PASS: native Linux VPS Rust sample → local workerd → isolated D1, including rejection and replay'
    : 'PASS: macOS portable synthetic sample → local workerd → isolated D1, including rejection and replay; native Linux VPS gate NOT RUN');
}finally{await mf.dispose();}
