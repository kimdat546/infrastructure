import './staging-qa.ts';
import {randomBytes} from 'node:crypto';
import {accessSync,constants,readFileSync} from 'node:fs';
import {spawnSync} from 'node:child_process';
import assert from 'node:assert/strict';
import {mock} from 'node:test';
import {resolve} from 'node:path';
import {loadMiniflare} from '../edge/miniflare-qa.ts';
import {envelope,fixtureKey,largestV2,syntheticV2,syntheticVps} from './qa-samples.ts';
const root=resolve('target/telemetry');
// Exercise the same bundled fetch handler as workerd. Freeze only its offer tests.
{
  const receiver=(await import(root+'/receiver.js')).default;
  const clock=1_800_000_000;
  const fakeClock=mock.method(Date,'now',()=>clock*1000+999);
  try{
    const url='https://telemetry.hypercoding.dev/v1/stable/thinkpad-e480';
    const offer=(expiry:number)=>`infra-v1 thinkpad-e480 42 ${expiry} ${'1'.repeat(64)} ${'2'.repeat(128)}`;
    const get=(value?:string):Promise<Response>=>receiver.fetch(new Request(url),{THINKPAD_RELEASE:value},{});
    for(const expiry of [clock+3600,clock+1]){
      const body=offer(expiry),res=await get(body);
      assert.equal(res.status,200);
      assert.deepEqual([...res.headers],[['cache-control','no-store'],['content-type','text/plain']]);
      assert.deepEqual(new Uint8Array(await res.arrayBuffer()),new TextEncoder().encode(body));
    }
    assert.equal((await get()).status,204);
    assert.equal((await get(offer(clock-1).slice(0,-1))).status,503,'malformed, even though expired');
    for(const expiry of [clock-1,clock]){
      const res=await get(offer(expiry));
      assert.equal(res.status,204,`expiry ${expiry}, now ${clock}: expected no offer`);
      assert.equal(res.headers.get('cache-control'),'no-store');
      assert.equal(res.body,null);
    }
  }finally{fakeClock.mock.restore();}
  console.log('PASS: ThinkPad offer bytes, headers, expiry boundaries, missing and malformed binding');
}
const {Miniflare}=loadMiniflare();
const linux=process.platform==='linux';
assert(linux || process.platform==='darwin','offline telemetry QA supports Linux or macOS');
if (linux) {
  for (const path of ['/proc/stat','/proc/meminfo','/proc/net/dev','/proc/uptime'])
    accessSync(path,constants.R_OK);
} else {
  console.log('NOT RUN: native Linux VPS /proc sampling and Rust-agent signature; using an invented receiver fixture on macOS');
}
const input=randomBytes(32).toString('hex');
function agent(...args:string[]){
  const result=spawnSync('target/debug/infra-agent',args,{input,encoding:'utf8',timeout:5000,env:{}});
  assert.equal(result.status,0,'native Linux VPS agent failed: '+args[0]);
  return result.stdout.trim();
}
const thinkpad=fixtureKey();
const mac=fixtureKey();
const fixtureVps=linux?null:fixtureKey();
const pub=fixtureVps?fixtureVps.publicHex:agent('public-key');
const mf=new Miniflare({host:'127.0.0.1',compatibilityDate:'2026-07-30',
  modulesRoot:root,modules:[{type:'ESModule',path:root+'/receiver.js'}],
  d1Databases:['MACHINES'],bindings:{VPS_KEY:pub,THINKPAD_KEY:thinkpad.publicHex,MAC_KEY:mac.publicHex}});
const url='https://telemetry.hypercoding.dev/v1/samples';
const now=Math.floor(Date.now()/1000);
try{
  const db=await mf.getD1Database('MACHINES');
  await db.prepare(readFileSync('apps/telemetry/schema.sql','utf8')).run();
  for(const name of ['audit','audit-index','history','retention-meta'])await db.prepare(readFileSync('apps/telemetry/'+name+'.sql','utf8')).run();
  // Expired and retained rows; the first accepted signed request prunes in waitUntil.
  const day=86400;
  const seedSample=(t:number)=>db.prepare('INSERT INTO machine_metrics(node,observed,cpu_bp) VALUES(?,?,?)').bind('mac',t,1).run();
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
  // Schema 2 rollout: v1 stays valid, malformed v2 is rejected before any write.
  const v1row={...syntheticVps(now),node:'thinkpad-e480'};
  const v2row=syntheticV2('thinkpad-e480',now);
  for(const bad of [{...v1row,schema:2},{...v1row,load_x100:null},{...v2row,schema:3},{...v2row,swap_bytes:[3,2]},
    {...v2row,psi_bp:{cpu:[1,2],memory:null,io:null}},{...v2row,temp_dc:1501},{...v2row,thermal:'hot'},
    {...v2row,mem_pressure:'high'},{...v2row,cpu_limit_pct:101},{...v2row,load_x100:[1.5,1,1]}])
    assert.equal(await send(encode(bad)),400,JSON.stringify(bad));
  assert.equal((await db.prepare('SELECT count(*) AS n FROM machine_status').first()).n,0);
  assert.equal(await count('SELECT count(*) AS n FROM telemetry_meta'),0,'unsigned or invalid requests never claim a prune');
  assert.equal(await send(raw),204);
  await eventually(async()=>await count("SELECT count(*) AS n FROM machine_metrics WHERE node='mac'")===1&&
    await count('SELECT count(*) AS n FROM agent_audit')===1);
  assert.equal(await count("SELECT count(*) AS n FROM machine_metrics WHERE node='mac' AND observed="+(now-29*day)),1);
  assert.equal(await count("SELECT count(*) AS n FROM agent_audit WHERE trace='"+'b'.repeat(32)+"'"),1);
  const claimed=await count("SELECT value AS n FROM telemetry_meta WHERE key='last_prune'");
  assert(claimed>=now&&claimed<=now+5);
  await seedSample(now-40*day);
  assert.equal(await send(raw),409);
  assert.equal(await send(encode({...v1row,observed:now-120})),204,'schema 1 accepted during rollout');
  assert.equal(await send(encode({...data,observed:now-121})),409);
  assert.equal(await send(encode(v2row)),204,'schema 2 accepted');
  assert.equal(await send(encode({...data,observed:now+1})),409);
  assert.equal((await db.prepare('SELECT count(*) AS n FROM machine_status').first()).n,2);
  // One history row per accepted sample; 409 responses add none. Linux uses the agent's own clock.
  const vps=JSON.parse(JSON.parse(raw).body);
  assert.deepEqual((await db.prepare("SELECT node,observed FROM machine_metrics WHERE node<>'mac' ORDER BY node,observed").all()).results,
    [{node:'thinkpad-e480',observed:now-120},{node:'thinkpad-e480',observed:now},{node:'vps',observed:vps.observed}]);
  assert.deepEqual(await db.prepare("SELECT cpu_bp,memory_total,memory_available,root_total,root_available,rx_bps,tx_bps,uptime_s FROM machine_metrics WHERE node='vps'").first(),
    {cpu_bp:vps.cpu_bp,memory_total:vps.memory_bytes?.[0]??null,memory_available:vps.memory_bytes?.[1]??null,
      root_total:vps.root_bytes?.[0]??null,root_available:vps.root_bytes?.[1]??null,
      rx_bps:vps.network_bps?.[0]??null,tx_bps:vps.network_bps?.[1]??null,uptime_s:vps.uptime_s});
  // Overload columns: null for schema 1, avg300 pressure windows and levels for schema 2.
  const overload='load1_x100,load5_x100,load15_x100,swap_used,swap_total,psi_cpu_bp,psi_memory_bp,psi_memory_full_bp,psi_io_bp,temp_dc,mem_pressure,thermal,cpu_limit_pct';
  const nulls=Object.fromEntries(overload.split(',').map(k=>[k,null]));
  assert.deepEqual({...await db.prepare(`SELECT ${overload} FROM machine_metrics WHERE node='thinkpad-e480' AND observed=?`).bind(now-120).first()},nulls);
  assert.deepEqual({...await db.prepare(`SELECT ${overload} FROM machine_metrics WHERE node='thinkpad-e480' AND observed=?`).bind(now).first()},
    {...nulls,load1_x100:352,load5_x100:287,load15_x100:240,swap_used:1048576,swap_total:2097152,psi_cpu_bp:512,
      psi_memory_bp:1500,psi_memory_full_bp:325,temp_dc:646});
  assert.deepEqual(JSON.parse((await db.prepare("SELECT payload FROM machine_status WHERE node='thinkpad-e480'").first()).payload),v2row);
  // macOS levels map to small integers; the largest allowed body passes the receiver end to end.
  const macKey=(row:object)=>envelope(row,mac,'infra-agent-v1');
  assert.equal(await send(macKey(largestV2('mac',now))),204);
  assert.deepEqual({...await db.prepare(`SELECT ${overload} FROM machine_metrics WHERE node='mac' AND observed=?`).bind(now).first()},
    {load1_x100:100_000_000,load5_x100:100_000_000,load15_x100:100_000_000,swap_used:Number.MAX_SAFE_INTEGER,
      swap_total:Number.MAX_SAFE_INTEGER,psi_cpu_bp:10000,psi_memory_bp:10000,psi_memory_full_bp:10000,psi_io_bp:10000,
      temp_dc:-400,mem_pressure:2,thermal:3,cpu_limit_pct:100});
  assert.equal(await send(macKey({...syntheticV2('mac',now+60),psi_bp:null,temp_dc:null,mem_pressure:'warn',thermal:'serious',cpu_limit_pct:70})),204);
  assert.deepEqual({...await db.prepare("SELECT mem_pressure,thermal,cpu_limit_pct FROM machine_metrics WHERE node='mac' AND observed=?").bind(now+60).first()},
    {mem_pressure:1,thermal:2,cpu_limit_pct:70});
  await new Promise(r=>setTimeout(r,100));
  assert.equal(await count('SELECT count(*) AS n FROM machine_metrics WHERE observed='+(now-40*day)),1,'second prune within the hour is skipped');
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
  // The Mac may report audit events under its own key (agent_audit CHECK allows 'mac').
  const macEvent={...event,node:'mac',trace:'d'.repeat(32),action:'sample',code:'accepted'};
  assert.equal(await send(signed(macEvent),endpoint),403,'mac events need the mac key');
  assert.equal(await send(envelope(macEvent,mac,'infra-audit-v1'),endpoint),204);
  assert.equal(await count("SELECT count(*) AS n FROM agent_audit WHERE node='mac'"),1);
  console.log(linux
    ? 'PASS: native Linux VPS Rust sample → local workerd → isolated D1, including rejection and replay'
    : 'PASS: macOS portable synthetic sample → local workerd → isolated D1, including rejection and replay; native Linux VPS gate NOT RUN');
}finally{await mf.dispose();}
