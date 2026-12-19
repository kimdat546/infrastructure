// Offline retention QA against an isolated Miniflare D1. No Cloudflare account, cron or live database.
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {loadMiniflare} from '../edge/miniflare-qa.ts';
import {AUDIT_NODES,AUDIT_RETENTION_DAYS,PRUNE_BATCH,PRUNE_INTERVAL_S,SAMPLE_RETENTION_DAYS,prune,retention,
  type PruneDB} from './retention.ts';
const {Miniflare}=loadMiniflare();
const sql=(name:string)=>readFileSync('apps/telemetry/'+name+'.sql','utf8');

// Owner decision 2026-12-19: 30 days of samples, 90 days of audit, pruned at most hourly in bounded batches.
assert.deepEqual([SAMPLE_RETENTION_DAYS,AUDIT_RETENTION_DAYS,PRUNE_INTERVAL_S,PRUNE_BATCH],[30,90,3600,500]);
assert.deepEqual(retention,{sampleDays:30,auditDays:90,intervalS:3600,batch:500});
const checked=(text:string)=>text.match(/node TEXT [A-Z ]*CHECK\(node IN \(([^)]*)\)\)/)![1].replace(/'/g,'').split(',').sort();
assert.deepEqual(checked(sql('audit')),[...AUDIT_NODES].sort(),'audit prune must cover every node allowed by audit.sql');
assert.deepEqual(checked(sql('history')),checked(sql('schema')),'history accepts the same nodes as machine_status');

const mf=new Miniflare({host:'127.0.0.1',compatibilityDate:'2026-07-30',modules:true,
  script:'export default {fetch(){return new Response(null,{status:404})}}',d1Databases:['MACHINES']});
try{
  const db=await mf.getD1Database('MACHINES');
  for(const name of ['schema','audit','audit-index','history','retention-meta'])await db.prepare(sql(name)).run();
  const d1=db as unknown as PruneDB;
  const day=86400,T=1_900_000_000;
  let trace=0;
  const sample=(node:string,t:number)=>db.prepare('INSERT INTO machine_metrics(node,observed,cpu_bp) VALUES(?,?,?)').bind(node,t,100).run();
  const event=(node:string,t:number)=>{
    const id=(++trace).toString(16).padStart(32,'0');
    return db.prepare('INSERT INTO agent_audit(node,trace,received,payload) VALUES(?,?,?,?)')
      .bind(node,id,t,JSON.stringify({node,trace:id})).run();
  };
  const rows=async(table:string,col:string)=>(await db.prepare(`SELECT ${col} AS t FROM ${table} ORDER BY t`).all()).results.map(r=>r.t);
  const reset=async()=>{for(const t of ['machine_metrics','agent_audit','telemetry_meta'])await db.prepare('DELETE FROM '+t).run();};

  // Boundaries: 29 days kept, exactly 30 kept, 31 deleted; audit 89 kept, exactly 90 kept, 91 deleted.
  await sample('vps',T-29*day);await sample('thinkpad-e480',T-30*day);await sample('mac',T-31*day);await sample('vps',T);
  await event('vps',T-89*day);await event('thinkpad-e480',T-90*day);await event('thinkpad-e480',T-91*day);await event('vps',T);
  assert.deepEqual(await prune(d1,T),{ran:true,samples:1,audit:1});
  assert.deepEqual(await rows('machine_metrics','observed'),[T-30*day,T-29*day,T]);
  assert.deepEqual(await rows('agent_audit','received'),[T-90*day,T-89*day,T]);

  // Once per hour: the meta row blocks re-runs until a full interval has passed.
  await sample('vps',T-60*day);
  for(const t of [T,T+1,T+PRUNE_INTERVAL_S-1])assert.deepEqual(await prune(d1,t),{ran:false});
  assert.equal((await rows('machine_metrics','observed')).length,4);
  // One hour later the exact-boundary rows (30 and 90 days at T) have also expired.
  assert.deepEqual(await prune(d1,T+PRUNE_INTERVAL_S),{ran:true,samples:2,audit:1});
  assert.deepEqual(await rows('machine_metrics','observed'),[T-29*day,T]);
  assert.deepEqual(await rows('agent_audit','received'),[T-89*day,T]);
  assert.deepEqual(await rows('telemetry_meta','value'),[T+PRUNE_INTERVAL_S]);
  // A clock step backwards never re-arms the guard early.
  assert.deepEqual(await prune(d1,T),{ran:false});

  // Concurrent requests: the conditional upsert lets exactly one claim the slot.
  const both=await Promise.all(Array.from({length:4},()=>prune(d1,T+2*PRUNE_INTERVAL_S)));
  assert.equal(both.filter(r=>r.ran).length,1);

  // Batch limit: at most `batch` rows per table per run, oldest first; recent rows untouched.
  await reset();
  for(let i=0;i<7;i++){await sample(i%2?'vps':'mac',T-40*day-i);await event(i%2?'vps':'thinkpad-e480',T-100*day-i);}
  await sample('vps',T-day);await event('vps',T-day);
  const cfg={...retention,batch:3};
  assert.deepEqual(await prune(d1,T,cfg),{ran:true,samples:3,audit:3});
  assert.deepEqual(await rows('machine_metrics','observed'),[T-40*day-3,T-40*day-2,T-40*day-1,T-40*day,T-day]);
  assert.deepEqual(await prune(d1,T+3600,cfg),{ran:true,samples:3,audit:3});
  assert.deepEqual(await prune(d1,T+7200,cfg),{ran:true,samples:1,audit:1});
  assert.deepEqual(await prune(d1,T+10800,cfg),{ran:true,samples:0,audit:0});
  assert.deepEqual(await rows('machine_metrics','observed'),[T-day]);
  assert.deepEqual(await rows('agent_audit','received'),[T-day]);

  // Configuration is validated before any write.
  for(const bad of [{batch:0},{batch:5001},{sampleDays:0},{auditDays:1.5},{intervalS:-1}])
    await assert.rejects(prune(d1,T+99999,{...retention,...bad}));
  assert.deepEqual(await rows('telemetry_meta','value'),[T+10800]);
  console.log('PASS: telemetry retention boundaries, hourly guard, concurrency and batch limit on isolated D1');
}finally{await mf.dispose();}
