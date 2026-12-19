// Offline QA for migrations/0002-telemetry-v2.sql on throwaway copies. No Cloudflare account or live D1.
// The "live" starting point is the schema deployed before v2: latest_samples + agent_audit (+ index).
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {DatabaseSync} from 'node:sqlite';
import {loadMiniflare} from '../edge/miniflare-qa.ts';
import {prune,type PruneDB} from './retention.ts';
const {Miniflare}=loadMiniflare();
const file=(name:string)=>readFileSync('apps/telemetry/'+name,'utf8');
const migration=file('migrations/0002-telemetry-v2.sql');
const rollback=file('migrations/0002-rollback.sql');

// Byte-for-byte the live DDL before v2 (schema.sql, audit.sql, audit-index.sql at 2ba7cbe).
const live=[
  `CREATE TABLE IF NOT EXISTS latest_samples (
  node TEXT PRIMARY KEY CHECK(node IN ('vps','thinkpad-e480','mac')),
  observed INTEGER NOT NULL CHECK(observed>=1700000000),
  payload TEXT NOT NULL CHECK(length(payload)<=1024 AND json_extract(payload,'$.node') IS node AND json_extract(payload,'$.observed') IS observed)
) STRICT`,
  `CREATE TABLE IF NOT EXISTS agent_audit (
  id INTEGER PRIMARY KEY,
  node TEXT NOT NULL CHECK(node IN ('thinkpad-e480','vps')),
  trace TEXT NOT NULL CHECK(length(trace)=32),
  received INTEGER NOT NULL,
  payload TEXT NOT NULL CHECK(length(payload)<=512 AND json_extract(payload,'$.node') IS node AND json_extract(payload,'$.trace') IS trace),
  UNIQUE(node,trace)
) STRICT`,
  'CREATE INDEX IF NOT EXISTS audit_by_node_time ON agent_audit(node,received)'];
const fresh=['schema.sql','audit.sql','audit-index.sql','history.sql','retention-meta.sql'].map(file);
/** Statements of a migration file, comments removed; no statement contains a semicolon in a literal. */
const statements=(sql:string)=>sql.split('\n').filter(l=>!l.startsWith('--')).join('\n')
  .split(/;\s*(?:\n|$)/).map(s=>s.trim()).filter(Boolean);
assert(!/\b(BEGIN|COMMIT|ROLLBACK)\b/i.test(statements(migration).join('\n')),'D1 rejects SQL transaction statements');

const T=1_900_000_000;
const sampleV1={schema:1,node:'vps',observed:T,cpu_bp:100,memory_bytes:[10,5],root_bytes:[10,8],network_bps:null,uptime_s:9};
const trace=(c:string)=>c.repeat(32);
const audits=[[3,'vps',trace('a'),T-10],[7,'thinkpad-e480',trace('b'),T-5],[9,'vps',trace('c'),T]] as const;
const payload=(node:string,t:string)=>JSON.stringify({node,trace:t});

// Normalized DDL: SQLite quotes renamed tables; IF NOT EXISTS is not stored. Compared to the fresh files.
const ddl=(rows:{name:unknown;sql:unknown}[])=>Object.fromEntries(rows.filter(r=>!String(r.name).startsWith('sqlite_'))
  .map(r=>[r.name,String(r.sql).replace(/"/g,'').replace(/ IF NOT EXISTS/g,'').replace(/\s+/g,' ').trim()]));
const plain=(rows:object[])=>rows.map(r=>({...r}));
const schemaSql="SELECT name,sql FROM sqlite_master WHERE sql IS NOT NULL ORDER BY name";

// ---- node:sqlite: the whole file inside one explicit transaction ----
function seeded(){
  const db=new DatabaseSync(':memory:');
  for(const s of live)db.exec(s);
  db.prepare('INSERT INTO latest_samples VALUES(?,?,?)').run('vps',T,JSON.stringify(sampleV1));
  for(const [id,node,t,at] of audits)
    db.prepare('INSERT INTO agent_audit(id,node,trace,received,payload) VALUES(?,?,?,?,?)').run(id,node,t,at,payload(node,t));
  return db;
}
function migrate(db:DatabaseSync,sql:string){
  db.exec('BEGIN');
  try{db.exec(sql);db.exec('COMMIT');}catch(e){db.exec('ROLLBACK');throw e;}
}
{
  const db=seeded();
  const before=db.prepare('SELECT id,node,trace,received,payload FROM agent_audit ORDER BY id').all();
  migrate(db,migration);
  const reference=new DatabaseSync(':memory:');
  for(const s of fresh)reference.exec(s);
  assert.deepEqual(ddl(db.prepare(schemaSql).all() as never),ddl(reference.prepare(schemaSql).all() as never),
    'migrated live DB has exactly the fresh v2 schema (tables, CHECKs, index)');
  assert.deepEqual(db.prepare('SELECT id,node,trace,received,payload FROM agent_audit ORDER BY id').all(),before,
    'agent_audit rebuild preserves ids and rows');
  assert.deepEqual(plain(db.prepare('SELECT node,observed,payload FROM machine_status').all()),
    [{node:'vps',observed:T,payload:JSON.stringify(sampleV1)}]);
  assert.equal((db.prepare("SELECT count(*) AS n FROM sqlite_master WHERE name IN ('latest_samples','agent_audit_v2')").get() as {n:number}).n,0);
  // New CHECK accepts mac and still rejects unknown nodes; ids continue after the copied maximum.
  db.prepare('INSERT INTO agent_audit(node,trace,received,payload) VALUES(?,?,?,?)').run('mac',trace('d'),T,payload('mac',trace('d')));
  assert.equal((db.prepare("SELECT id FROM agent_audit WHERE node='mac'").get() as {id:number}).id,10);
  assert.throws(()=>db.prepare('INSERT INTO agent_audit(node,trace,received,payload) VALUES(?,?,?,?)')
    .run('lab',trace('e'),T,payload('lab',trace('e'))),/CHECK/);
  assert.throws(()=>db.prepare('INSERT INTO agent_audit(node,trace,received,payload) VALUES(?,?,?,?)')
    .run('vps',trace('a'),T,payload('vps',trace('a'))),/UNIQUE/);
  assert.throws(()=>db.prepare('INSERT INTO machine_status VALUES(?,?,?)').run('mac',T,'{"node":"vps"}'),/CHECK/);
  assert(db.prepare('EXPLAIN QUERY PLAN SELECT id FROM agent_audit WHERE node IN (?) AND received<?').all('vps',T)
    .some(r=>String((r as {detail:unknown}).detail).includes('audit_by_node_time')),'audit prune still uses the index');

  // Rollback: back to the old names and CHECK; mac rows are the only data not carried back.
  migrate(db,rollback);
  assert.deepEqual(db.prepare('SELECT id,node,trace,received,payload FROM agent_audit ORDER BY id').all(),before);
  assert.deepEqual(plain(db.prepare('SELECT node,observed FROM latest_samples').all()),[{node:'vps',observed:T}]);
  assert.throws(()=>db.prepare('INSERT INTO agent_audit(node,trace,received,payload) VALUES(?,?,?,?)')
    .run('mac',trace('f'),T,payload('mac',trace('f'))),/CHECK/);
  const old=new DatabaseSync(':memory:');
  for(const s of live)old.exec(s);
  const kept=ddl(db.prepare(schemaSql).all() as never);
  delete kept.machine_metrics;delete kept.telemetry_meta;
  assert.deepEqual(kept,ddl(old.prepare(schemaSql).all() as never),'rollback restores the pre-v2 DDL; history tables are kept');
}
{
  // A failure in the last statement leaves the old schema and rows untouched.
  const db=seeded();
  const snapshot=()=>[db.prepare(schemaSql).all(),db.prepare('SELECT * FROM agent_audit ORDER BY id').all(),
    db.prepare('SELECT * FROM latest_samples').all()];
  const before=snapshot();
  db.exec('CREATE TABLE blocker(x)');db.exec('CREATE INDEX audit_by_node_time_x ON blocker(x)');
  const broken=migration.replace('CREATE INDEX audit_by_node_time ON agent_audit(node,received)',
    'CREATE INDEX audit_by_node_time_x ON agent_audit(node,received)');
  assert.throws(()=>migrate(db,broken),/already exists/);
  db.exec('DROP TABLE blocker');
  assert.deepEqual(snapshot(),before,'failed migration rolls back completely');
  // Applying twice is refused instead of silently changing data.
  migrate(db,migration);
  assert.throws(()=>migrate(db,migration),/no such table: latest_samples/);
}

// ---- Miniflare D1: the same statements as one batch (D1's transactional unit) ----
const mf=new Miniflare({host:'127.0.0.1',compatibilityDate:'2026-07-30',modules:true,
  script:'export default {fetch(){return new Response(null,{status:404})}}',d1Databases:['MACHINES','BROKEN']});
try{
  const db=await mf.getD1Database('MACHINES');
  for(const s of live)await db.prepare(s).run();
  await db.prepare('INSERT INTO latest_samples VALUES(?,?,?)').bind('vps',T,JSON.stringify(sampleV1)).run();
  for(const [id,node,t,at] of audits)
    await db.prepare('INSERT INTO agent_audit(id,node,trace,received,payload) VALUES(?,?,?,?,?)').bind(id,node,t,at,payload(node,t)).run();
  const before=(await db.prepare('SELECT id,node,trace,received,payload FROM agent_audit ORDER BY id').all()).results;

  // Batch atomicity on D1: a failing final statement undoes the rename and the rebuild.
  const broken=await mf.getD1Database('BROKEN');
  for(const s of live)await broken.prepare(s).run();
  await broken.prepare('INSERT INTO agent_audit(id,node,trace,received,payload) VALUES(?,?,?,?,?)').bind(3,'vps',trace('a'),T,payload('vps',trace('a'))).run();
  const steps=statements(migration);
  await assert.rejects(broken.batch([...steps.map(s=>broken.prepare(s)),broken.prepare('SELECT * FROM missing_table')]));
  assert.deepEqual((await broken.prepare("SELECT name FROM sqlite_master WHERE type='table' AND name NOT LIKE '\\_%' ESCAPE '\\' AND name NOT LIKE 'sqlite%' ORDER BY name").all()).results.map(r=>r.name),
    ['agent_audit','latest_samples'],'failed D1 batch leaves the live schema');
  assert.equal((await broken.prepare('SELECT count(*) AS n FROM agent_audit').first())!.n,1);

  await db.batch(steps.map(s=>db.prepare(s)));
  assert.deepEqual((await db.prepare('SELECT id,node,trace,received,payload FROM agent_audit ORDER BY id').all()).results,before);
  assert.equal((await db.prepare('SELECT count(*) AS n FROM machine_status').first())!.n,1);
  await db.prepare('INSERT INTO agent_audit(node,trace,received,payload) VALUES(?,?,?,?)').bind('mac',trace('d'),T-200*86400,payload('mac',trace('d'))).run();

  // Retention runs unchanged against the renamed tables, including mac audit rows.
  await db.prepare('INSERT INTO machine_metrics(node,observed,cpu_bp,load1_x100,thermal) VALUES(?,?,?,?,?)').bind('mac',T-31*86400,1,350,0).run();
  await db.prepare('INSERT INTO machine_metrics(node,observed,cpu_bp) VALUES(?,?,?)').bind('vps',T-86400,1).run();
  assert.deepEqual(await prune(db as unknown as PruneDB,T),{ran:true,samples:1,audit:1});
  assert.deepEqual((await db.prepare('SELECT node FROM machine_metrics').all()).results,[{node:'vps'}]);
  assert.equal((await db.prepare("SELECT count(*) AS n FROM agent_audit WHERE node='mac'").first())!.n,0);
  assert.deepEqual(await prune(db as unknown as PruneDB,T+1),{ran:false});
  console.log('PASS: telemetry v2 migration on node:sqlite and Miniflare D1 copies: schema equals fresh files, audit rows and ids preserved, atomic failure, rollback, retention after rename');
}finally{await mf.dispose();}
