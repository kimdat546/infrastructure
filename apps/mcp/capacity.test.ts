// Node 24: SQLite unit tests and locked local Miniflare D1 + Rust Wasm contract tests.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { generateKeyPairSync, sign } from 'node:crypto';
import { loadMiniflare } from '../edge/miniflare-qa.ts';
import { DatabaseSync } from 'node:sqlite';
import test from 'node:test';
import { handle, latestSql, readCapacity, useModule, type McpEnv } from './worker.ts';

const windowSql = readFileSync('crates/infra-finops-json/src/placement_window.sql', 'utf8')
  .replace("unixepoch('now')", 'CAST(?1 AS INTEGER)');
const now = 1_800_000_000;
test('one bound snapshot: two fixed SELECTs against the telemetry DDL', async () => {
  const db = new DatabaseSync(':memory:');
  try {
    for (const file of ['schema', 'history']) db.exec(readFileSync('apps/telemetry/' + file + '.sql', 'utf8'));
    const hist = db.prepare('INSERT INTO machine_metrics(observed,node,cpu_bp,memory_total,memory_available) VALUES(?,?,?,?,?)');
    for (const id of ['mac', 'thinkpad-e480', 'vps']) {
      for (let i = 0; i < 288; i++) hist.run(now - 300 * i, id, 1500, 8192, 4096);
    }
    db.prepare('INSERT INTO machine_status VALUES(?,?,?)').run('mac', now,
      JSON.stringify({schema:1,node:'mac',observed:now,cpu_bp:1500,memory_bytes:[8192,4096]}));
    const statements: string[] = [];
    const calls: (() => unknown[])[] = [];
    const binding = {
      prepare(sql: string) {
        statements.push(sql);
        const q = db.prepare(sql);
        let bound: number | undefined;
        calls.push(() => bound === undefined ? q.all() : q.all({'1': bound}));
        return { bind(n: number) { bound = n; return this; } };
      },
      async batch(parts: unknown[]) {
        assert.equal(parts.length, 2);
        return calls.map(fn => ({success:true,results:fn()}));
      },
    };
    const out = await readCapacity(binding, windowSql, now);
    assert.deepEqual(statements, [latestSql, windowSql]);
    assert.equal(out.latest.length, 1);
    for (const r of out.window as Record<string, unknown>[]) {
      assert.equal(r.n, 288); assert.equal(r.as_of, now); assert.equal(r.cpu_ram_slots, 288);
    }
    assert.equal(out.window.length, 3);
  } finally { db.close(); }
});

test('fixed error for absent, partial, unsafe, oversized and timed-out reads', async () => {
  type Db = NonNullable<McpEnv['MACHINES']>;
  const stmt = { bind() { return this; } };
  const ok = {success:true,results:[]};
  const batch = (results: unknown[]): Db => ({
    prepare: () => stmt, batch: async () => results as typeof ok[],
  });
  for (const db of [
    undefined, {prepare: () => {throw Error('PRIVATE');},batch:async()=>[]},
    batch([ok]), batch([ok,{...ok,success:false}]), batch([ok,{...ok,results:'PRIVATE'}]),
    batch([{...ok,results:[1,2,3,4]},ok]), batch([ok,{...ok,results:[Number.MAX_SAFE_INTEGER+1]}]),
    batch([ok,{...ok,results:['PRIVATE'.repeat(6000)]}]),
    {prepare:()=>stmt,batch:()=>new Promise<never>(()=>{})},
  ]) await assert.rejects(() => readCapacity(db, windowSql, now), {message:'capacity_unavailable'});
});

// Real Worker request -> authorized private continuation -> bound local D1
// batch -> Rust projection. No Cloudflare account, remote D1 or stored key.
function fixtureOwner() {
  const issuer = 'https://capacity-qa.cloudflareaccess.com', owner = 'qa@example.test';
  const resource = 'https://example.test/mcp', aud = 'b'.repeat(64);
  const { publicKey, privateKey } = generateKeyPairSync('rsa', {modulusLength:2048});
  const jwk = {...publicKey.export({format:'jwk'}),kid:'qa',alg:'RS256',use:'sig'};
  const enc = (x: object) => Buffer.from(JSON.stringify(x)).toString('base64url');
  const at = Math.floor(Date.now()/1000);
  const message = enc({alg:'RS256',kid:'qa'})+'.'+enc({iss:issuer,aud:[aud],type:'app',
    email:owner,sub:'fixture',iat:at-2,nbf:at-2,exp:at+240});
  const token = message+'.'+sign('RSA-SHA256',Buffer.from(message),privateKey).toString('base64url');
  const env = {ISSUER:issuer,OWNER:owner,RESOURCE:resource,AUDIENCE:aud,
    READ_ENABLED:'true',CAPACITY_READ_ENABLED:'true'};
  const fetcher = (async (url: string) => {
    assert.equal(url,issuer+'/cdn-cgi/access/certs');
    return Response.json({keys:[jwk]});
  }) as typeof fetch;
  return async (read: typeof readCapacity) => {
    const req = new Request(resource,{method:'POST',headers:{'content-type':'application/json',
      accept:'application/json, text/event-stream','mcp-protocol-version':'2025-11-25',
      'cf-access-jwt-assertion':token},body:JSON.stringify({jsonrpc:'2.0',id:1,method:'tools/call',
      params:{name:'get_machine_capacity',arguments:{}}})});
    const response = await handle(req, env, fetcher, ()=>{}, read);
    assert.equal(response.status,200);
    const rpc = await response.json() as {result:{content:{text:string}[];isError:boolean}};
    assert.equal(rpc.result.isError,false);
    return JSON.parse(rpc.result.content[0].text);
  };
}

test('locked Miniflare D1: integer slots survive the numeric JS binding', async t => {
  const { Miniflare } = loadMiniflare();
  useModule(new WebAssembly.Module(readFileSync('target/wasm32-unknown-unknown/release/infra_mcp_edge.wasm')));
  const invoke = fixtureOwner();
  const mf = new Miniflare({host:'127.0.0.1', cf:false, modules:true, compatibilityDate:'2026-07-30',
    script:'export default {fetch(){return new Response(null,{status:404})}}',
    d1Databases:['MACHINES'], d1Persist:false});
  try {
    const db = await mf.getD1Database('MACHINES');
    for (const f of ['schema','history']) await db.prepare(readFileSync('apps/telemetry/'+f+'.sql','utf8')).run();
    for (const hole of [true,false]) await t.test(hole ? '288 samples, one empty slot' : '289 samples, all slots', async () => {
      // Observe the old answer as a negative control, then the real unmodified Worker query.
      for (const original of [true,false]) {
        const expectedSlots = hole ? (original ? 288 : 287) : (original ? 289 : 288);
        const view = await invoke(async (_binding, sql, at) => {
          assert.equal(sql,windowSql);
          // Seed at the exact evaluation clock, not an approximate wall time before startup.
          const seed = `WITH RECURSIVE samples(i) AS (VALUES(0) UNION ALL SELECT i+1 FROM samples WHERE i<287)
            INSERT INTO machine_metrics(node,observed,cpu_bp,memory_total,memory_available)
            SELECT 'mac',?1-(CASE WHEN i=100 AND ?2=1 THEN 29990 ELSE 300*i+100 END),1500,8192,4096 FROM samples`;
          await db.prepare('DELETE FROM machine_metrics').run();
          await db.prepare(seed).bind(at, Number(hole)).run();
          const observed = at-100;
          const status = JSON.stringify({schema:1,node:'mac',observed,cpu_bp:1500,
            memory_bytes:[8192,4096],root_bytes:null,uptime_s:null,network_bps:null});
          await db.prepare("INSERT OR REPLACE INTO machine_status VALUES('mac',?,?)").bind(observed,status).run();
          if (!hole) await db.prepare("INSERT INTO machine_metrics(node,observed,cpu_bp,memory_total,memory_available) VALUES('mac',?1-150,1500,8192,4096)").bind(at).run();
          return readCapacity(db,original ? sql.replace('CAST(?1 AS INTEGER)','?1') : sql,at);
        });
        assert.equal(view.machines[0].latest.age_s,100);
        assert.equal(view.machines[0].latest.ram_available_bytes,4096);
        const w = view.machines[0].window_24h;
        assert.equal(w.machine_id,'mac');
        assert.equal(w.coverage.samples,hole ? 288 : 289);
        assert.equal(w.coverage.occupied_5m_slots,expectedSlots);
        const covered = expectedSlots===288;
        assert.equal(w.coverage.reason,covered ? 'covered' : 'incomplete_slots');
        assert.equal(w.pressure_at_reference,covered ? 'low' : 'unknown');
        assert.equal(view.reserved,false); assert.equal(view.execution_authorized,false);
      }
    });
  } finally { await mf.dispose(); }
});
