// Node 24. Agent inbox through the real infra-mcp-dev adapter (TypeScript + Rust
// Wasm) against the real migration SQL on an in-memory SQLite database shaped
// like the D1 binding (batch = one transaction). No network, Cloudflare account,
// live D1 or deployment.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { generateKeyPairSync, sign } from 'node:crypto';
import { DatabaseSync } from 'node:sqlite';
import { handle, useModule, type D1Like, type McpEnv } from './worker.ts';

const wasm = readFileSync('target/wasm32-unknown-unknown/release/infra_mcp_edge.wasm');
const fresh = () => useModule(new WebAssembly.Module(wasm));
const issuer = 'https://fixture.cloudflareaccess.com';
const aud = 'a'.repeat(64);
const owner = 'owner@example.test';
const resource = 'https://mcp.example.test/mcp';
const claudeSvc = 'abc123.access';
const dotClient = 'chatgpt-dot';

// Controlled clock: the Worker reads Date.now() for claims, leases and retention.
let clock = Date.UTC(2026, 11, 19, 8, 0, 0);
Date.now = () => clock;
const nowSecs = () => Math.floor(clock / 1000);
const advance = (secs: number) => { clock += secs * 1000; };

const { publicKey, privateKey } = generateKeyPairSync('rsa', { modulusLength: 2048 });
const jwk = { ...publicKey.export({ format: 'jwk' }), kid: 'k1', alg: 'RS256', use: 'sig' };
const to64 = (x: object) => Buffer.from(JSON.stringify(x)).toString('base64url');
function issue(claims: object) {
  const now = nowSecs();
  const data = to64({ alg: 'RS256', typ: 'JWT', kid: 'k1' }) + '.' +
    to64({ iss: issuer, aud: [aud], type: 'app', iat: now - 5, nbf: now - 5, exp: now + 250, ...claims });
  return data + '.' + sign('RSA-SHA256', Buffer.from(data), privateKey).toString('base64url');
}
const who = {
  claude: () => issue({ common_name: claudeSvc, sub: '' }),
  dot: () => issue({ email: owner, sub: 'user-1', client_id: dotClient }),
  unmapped: () => issue({ email: owner, sub: 'user-1' }), // client id "access-user"
};
const fetcher = (async () => Response.json({ keys: [jwk] })) as unknown as typeof fetch;

// D1-shaped binding over node:sqlite running the real migration.
const sqlite = new DatabaseSync(':memory:');
sqlite.exec('PRAGMA foreign_keys = ON');
sqlite.exec(readFileSync('apps/mcp/migrations/0001_agent_inbox.sql', 'utf8'));
let batches = 0;
let failNext = false;
const db: D1Like = {
  prepare: (sql: string) => ({ bind: (...values: unknown[]) => ({ sql, values }) }),
  async batch(statements: unknown[]) {
    await Promise.resolve(); // yield like a real binding so calls interleave
    batches++;
    if (failNext) { failNext = false; throw Error('D1 unavailable'); }
    sqlite.exec('BEGIN IMMEDIATE');
    try {
      const out = (statements as { sql: string; values: (string | number | null)[] }[]).map(s => {
        const st = sqlite.prepare(s.sql);
        if (st.columns().length) return { results: st.all(...s.values), meta: { changes: 0 } };
        return { results: [], meta: { changes: Number(st.run(...s.values).changes) } };
      });
      sqlite.exec('COMMIT');
      return out;
    } catch (e) {
      sqlite.exec('ROLLBACK');
      throw e;
    }
  },
};

const env: McpEnv = {
  ISSUER: issuer, AUDIENCE: aud, OWNER: owner, RESOURCE: resource, SERVICE_TOKENS: claudeSvc,
  READ_ENABLED: 'false', INBOX_ENABLED: 'true', INBOX_AGENTS: `claude=${claudeSvc},dot=${dotClient}`,
  RATE_LIMIT_PER_MINUTE: '600', DB: db,
};
const logs: string[] = [];
const log = (l: string) => { logs.push(l); };
let rpcId = 0;
async function tool(token: string, name: string, args: object = {}, e: McpEnv = env) {
  const id = ++rpcId;
  const r = await handle(new Request(resource, {
    method: 'POST',
    headers: {
      'content-type': 'application/json', accept: 'application/json, text/event-stream',
      'mcp-protocol-version': '2025-11-25', 'cf-access-jwt-assertion': token,
    },
    body: JSON.stringify({ jsonrpc: '2.0', id, method: 'tools/call', params: { name, arguments: args } }),
  }), e, fetcher, log);
  const text = await r.text();
  if (r.status !== 200) return { status: r.status, error: JSON.parse(text).error, data: null as any };
  const body = JSON.parse(text);
  assert.equal(body.id, id);
  return { status: 200, error: body.result.isError ? JSON.parse(body.result.content[0].text).error : null,
    data: JSON.parse(body.result.content[0].text) };
}
const lastAudit = () => JSON.parse(logs.filter(l => l.includes('"mcp_audit"')).at(-1)!);
const count = (table: string) => (sqlite.prepare(`SELECT count(*) AS n FROM ${table}`).get() as { n: number }).n;

fresh();

// Flag off (default and non-exact values): 503 and the store is never touched.
for (const INBOX_ENABLED of [undefined, 'false', '1', 'TRUE']) {
  fresh();
  const before = batches;
  const r = await tool(who.claude(), 'task_create', { title: 'x' }, { ...env, INBOX_ENABLED });
  assert.equal(r.status, 503, String(INBOX_ENABLED));
  assert.equal(batches, before);
}
fresh();
// Reads stay independent: READ_ENABLED=false keeps infrastructure tools closed.
assert.equal((await tool(who.claude(), 'get_system_status')).status, 503);

// Create + list; creator is the verified agent, assignee must be a configured agent.
const t1 = await tool(who.dot(), 'task_create', { title: 'Fix CI on PR #6', body: 'clippy fails', assignee: 'claude',
  links: ['https://github.com/kimdat546/infrastructure/pull/6'] });
assert.equal(t1.error, null);
assert.equal(t1.data.created_by, 'dot');
const t2 = await tool(who.claude(), 'task.create', { title: 'Unassigned chore' });
assert.equal(t2.error, null, 'dotted alias accepted');
assert.equal(lastAudit().tool, 'task_create');
assert.equal((await tool(who.claude(), 'task_create', { title: 't', assignee: 'mallory' })).error, 'invalid_argument');
{
  const l = await tool(who.claude(), 'tasks_list', { status: 'open', assignee: 'claude' });
  assert.deepEqual(l.data.tasks.map((t: { id: number }) => t.id), [t1.data.id]);
  assert.equal(l.data.tasks[0].created_by, 'dot');
  assert.deepEqual(l.data.tasks[0].links, ['https://github.com/kimdat546/infrastructure/pull/6']);
  assert.equal((await tool(who.claude(), 'tasks_list', { status: 'open' })).data.tasks.length, 2);
}

// Identity cannot be spoofed: identity fields in arguments are rejected, and
// rows always carry the verified agent name.
for (const [name, args] of [
  ['task_create', { title: 't', created_by: 'claude' }],
  ['task_comment', { id: t1.data.id, body: 'b', author: 'claude' }],
  ['task_claim', { id: t1.data.id, claimed_by: 'claude' }],
] as const) {
  const r = await tool(who.dot(), name, args);
  assert.equal(r.error, 'invalid_argument', name);
  assert.equal(r.data.field, 'unknown_argument', name);
}
assert.equal((await tool(who.unmapped(), 'tasks_list')).error, 'inbox_forbidden');
assert.equal(lastAudit().client_id, 'access-user');

// Claim race: two agents claim the unassigned task concurrently; exactly one wins.
{
  const [a, b] = await Promise.all([
    tool(who.claude(), 'task_claim', { id: t2.data.id }),
    tool(who.dot(), 'task_claim', { id: t2.data.id }),
  ]);
  const winners = [a, b].filter(r => r.error === null);
  assert.equal(winners.length, 1, JSON.stringify([a, b]));
  const loser = [a, b].find(r => r.error !== null)!;
  assert.equal(loser.error, 'claimed_by_other');
  const row = sqlite.prepare('SELECT status, claimed_by FROM tasks WHERE id = ?').get(t2.data.id) as any;
  assert.equal(row.status, 'claimed');
  assert.equal(row.claimed_by, winners[0].data.claimed_by);
}
// Assigned task: only the assignee may claim it.
assert.equal((await tool(who.dot(), 'task_claim', { id: t1.data.id })).error, 'assigned_to_other');
const claim = await tool(who.claude(), 'task_claim', { id: t1.data.id, lease_seconds: 600 });
assert.equal(claim.error, null);
assert.equal(claim.data.claim_expires_at, nowSecs() + 600);
assert.equal((await tool(who.claude(), 'task_claim', { id: 999 })).error, 'not_found');

// Lease expiry: a dead agent's claim frees up. Unassigned task t3 claimed by
// dot, then dot disappears; after the lease it reads as open and claude takes it.
const t3 = await tool(who.claude(), 'task_create', { title: 'Lease test' });
assert.equal((await tool(who.dot(), 'task_claim', { id: t3.data.id, lease_seconds: 300 })).error, null);
assert.equal((await tool(who.claude(), 'task_claim', { id: t3.data.id })).error, 'claimed_by_other');
advance(301);
{
  const l = await tool(who.claude(), 'tasks_list', { status: 'open' });
  assert(l.data.tasks.some((t: { id: number }) => t.id === t3.data.id), 'expired claim lists as open');
  const r = await tool(who.claude(), 'task_claim', { id: t3.data.id });
  assert.equal(r.error, null);
  assert.equal(r.data.claimed_by, 'claude');
  // The previous claimer can no longer complete it.
  assert.equal((await tool(who.dot(), 'task_complete', { id: t3.data.id, result: 'late' })).error, 'not_claimer');
}

// Comments: author is the verified agent; get returns messages, paging by id.
{
  const c1 = await tool(who.dot(), 'task_comment', { id: t1.data.id, body: 'Any progress?' });
  const c2 = await tool(who.claude(), 'task.comment', { id: t1.data.id, body: 'Working on it in mono/fix-ci' });
  assert.equal(c1.data.author, 'dot');
  assert.equal(c2.data.author, 'claude');
  const g = await tool(who.dot(), 'task_get', { id: t1.data.id });
  assert.equal(g.data.task.status, 'claimed');
  assert.equal(g.data.task.body, 'clippy fails');
  assert.deepEqual(g.data.messages.map((m: any) => [m.author, m.body]),
    [['dot', 'Any progress?'], ['claude', 'Working on it in mono/fix-ci']]);
  const newer = await tool(who.dot(), 'task_get', { id: t1.data.id, after_message_id: c1.data.message_id });
  assert.deepEqual(newer.data.messages.map((m: any) => m.id), [c2.data.message_id]);
  assert.equal((await tool(who.dot(), 'task_comment', { id: 999, body: 'x' })).error, 'not_found');
}

// Complete: only the claimer; PR link appended; result stored.
{
  const pr = 'https://github.com/kimdat546/infrastructure/pull/9';
  assert.equal((await tool(who.dot(), 'task_complete', { id: t1.data.id, result: 'x' })).error, 'not_claimer');
  assert.equal((await tool(who.claude(), 'task_complete', { id: t1.data.id, result: 'r', pr_url: 'https://evil.example/pull/1' })).error,
    'invalid_argument');
  const done = await tool(who.claude(), 'task_complete', { id: t1.data.id, result: 'Fixed clippy; CI green', pr_url: pr });
  assert.equal(done.error, null);
  assert.equal(done.data.status, 'done');
  assert.deepEqual(done.data.links, ['https://github.com/kimdat546/infrastructure/pull/6', pr]);
  const g = await tool(who.dot(), 'task_get', { id: t1.data.id });
  assert.equal(g.data.task.result, 'Fixed clippy; CI green');
  assert.equal(g.data.task.claim_expires_at, null);
  assert.equal((await tool(who.claude(), 'task_complete', { id: t1.data.id, result: 'again' })).error, 'not_claimer');
  // The creator may cancel an unclaimed task; others may not.
  const t4 = await tool(who.dot(), 'task_create', { title: 'Cancel me' });
  assert.equal((await tool(who.claude(), 'task_complete', { id: t4.data.id, result: 'no', status: 'cancelled' })).error, 'not_claimer');
  assert.equal((await tool(who.dot(), 'task_complete', { id: t4.data.id, result: 'obsolete', status: 'cancelled' })).data.status, 'cancelled');
}

// Size limits (Rust validation, then the migration's CHECK constraints as a backstop).
for (const [name, args] of [
  ['task_create', { title: 'x'.repeat(201) }],
  ['task_create', { title: 't', body: 'x'.repeat(4001) }],
  ['task_comment', { id: t2.data.id, body: 'x'.repeat(4001) }],
  ['task_create', { title: 't', links: Array.from({ length: 9 }, (_, i) => `https://x.example/${i}`) }],
] as const) {
  assert.equal((await tool(who.dot(), name, args)).error, 'invalid_argument', name);
}
assert.throws(() => sqlite.prepare("INSERT INTO tasks(title,created_by,created_at,updated_at) VALUES (?, 'dot', 1, 1)")
  .run('x'.repeat(201)), /CHECK/);
assert.throws(() => sqlite.prepare("INSERT INTO tasks(title,created_by,status,created_at,updated_at) VALUES ('t','dot','claimed',1,1)")
  .run(), /CHECK/);
// Over-large request body is refused before Rust parses it.
assert.equal((await tool(who.dot(), 'task_comment', { id: t2.data.id, body: 'é'.repeat(9000) })).status, 413);
// Message cap per task and active-task cap.
{
  const insert = sqlite.prepare('INSERT INTO messages(task_id,author,body,created_at) VALUES (?,?,?,?)');
  const have = (sqlite.prepare('SELECT count(*) n FROM messages WHERE task_id=?').get(t2.data.id) as any).n;
  for (let i = have; i < 100; i++) insert.run(t2.data.id, 'dot', 'm' + i, nowSecs());
  assert.equal((await tool(who.dot(), 'task_comment', { id: t2.data.id, body: 'one more' })).error, 'message_limit');
  const g = await tool(who.dot(), 'task_get', { id: t2.data.id });
  assert.equal(g.data.messages.length, 50);
  assert.equal(g.data.more_messages, true);
  const active = (sqlite.prepare("SELECT count(*) n FROM tasks WHERE status IN ('open','claimed')").get() as any).n;
  const add = sqlite.prepare("INSERT INTO tasks(title,created_by,created_at,updated_at) VALUES ('filler','dot',?,?)");
  for (let i = active; i < 500; i++) add.run(nowSecs(), nowSecs());
  assert.equal((await tool(who.dot(), 'task_create', { title: 'overflow' })).error, 'inbox_full');
  sqlite.exec("DELETE FROM tasks WHERE title='filler'");
}

// Store failure: tool error, audited as store_error, no partial write.
failNext = true;
assert.equal((await tool(who.dot(), 'task_create', { title: 'lost' })).error, 'store_unavailable');
assert.equal(lastAudit().outcome, 'store_error');
assert.equal((sqlite.prepare("SELECT count(*) n FROM tasks WHERE title='lost'").get() as any).n, 0);

// Per-client rate limit applies to inbox calls (override 3/min for claude).
{
  fresh();
  const limited = { ...env, RATE_LIMIT_OVERRIDES: `${claudeSvc}=3` };
  for (let i = 0; i < 3; i++) assert.equal((await tool(who.claude(), 'tasks_list', {}, limited)).status, 200);
  const before = batches;
  assert.equal((await tool(who.claude(), 'tasks_list', {}, limited)).status, 429);
  assert.equal(lastAudit().outcome, 'rate_limited');
  assert.equal(batches, before, 'rate-limited call never reaches D1');
  assert.equal((await tool(who.dot(), 'tasks_list', {}, limited)).status, 200, 'other client unaffected');
}

// Retention: done/cancelled tasks untouched for 90 days are pruned with their
// messages, at most 20 tasks per run and at most once per hour per isolate.
{
  fresh();
  sqlite.exec('DELETE FROM messages; DELETE FROM tasks');
  const old = nowSecs() - 91 * 86400;
  const add = sqlite.prepare('INSERT INTO tasks(title,status,created_by,claimed_by,created_at,updated_at) VALUES (?,?,?,?,?,?)');
  const msg = sqlite.prepare('INSERT INTO messages(task_id,author,body,created_at) VALUES (?,?,?,?)');
  for (let i = 0; i < 25; i++) {
    const id = Number(add.run('old' + i, i % 2 ? 'done' : 'cancelled', 'dot', 'claude', old, old).lastInsertRowid);
    msg.run(id, 'dot', 'bye', old);
  }
  add.run('old open', 'open', 'dot', null, old, old);                // never pruned: not finished
  add.run('recent done', 'done', 'dot', 'claude', nowSecs() - 86400, nowSecs() - 86400); // too recent
  await tool(who.dot(), 'tasks_list'); // first inbox call in this isolate prunes
  assert.equal(count('tasks'), 7);
  assert.equal(count('messages'), 5);
  const prune = JSON.parse(logs.filter(l => l.includes('inbox_prune')).at(-1)!);
  assert.deepEqual(prune, { type: 'inbox_prune', messages: 20, tasks: 20 });
  await tool(who.dot(), 'tasks_list'); // within the hour: no prune
  assert.equal(count('tasks'), 7);
  advance(3601);
  await tool(who.dot(), 'tasks_list');
  assert.equal(count('tasks'), 2);
  assert.equal(count('messages'), 0);
  const left = sqlite.prepare('SELECT title FROM tasks ORDER BY id').all().map((r: any) => r.title);
  assert.deepEqual(left, ['old open', 'recent done']);
}

// Every call is audited with the verified client id; no assertions in logs.
const audits = logs.filter(l => l.includes('"mcp_audit"')).map(l => JSON.parse(l));
assert(audits.length > 40);
const odd = audits.filter(a => !(a.route === 'mcp' || a.outcome === 'not_configured'));
assert.deepEqual(odd, []);
assert(audits.every(a => typeof a.outcome === 'string' && a.outcome !== 'pending'));
assert(audits.some(a => a.client_id === claudeSvc && a.tool === 'task_claim' && a.outcome === 'ok'));
assert(!logs.join('\n').includes('eyJ'), 'no JWTs in logs');
console.log('infra-mcp-dev inbox: %d audit lines, all assertions passed', audits.length);
