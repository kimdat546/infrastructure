// Node 24, in-memory SQLite only. No provider, binding or credentials.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { DatabaseSync } from 'node:sqlite';
import test from 'node:test';
import { latestSql, readCapacity, type McpEnv } from './worker.ts';

const windowSql = readFileSync('crates/infra-finops-json/src/placement_window.sql', 'utf8')
  .replace("unixepoch('now')", '?1');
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
