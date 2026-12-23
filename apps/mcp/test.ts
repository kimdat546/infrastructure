// Node 24. Exercises the real infra-mcp-dev adapter (TypeScript + Rust Wasm) with
// requests shaped like Claude Code, Codex, zptah and headless agents. Keys are
// generated in memory; no network, Cloudflare account or deployment.
import assert from 'node:assert/strict';
import { mock } from 'node:test';
import { readFileSync } from 'node:fs';
import { generateKeyPairSync, sign } from 'node:crypto';
import { handle, useModule, type McpEnv } from './worker.ts';

const bytes = readFileSync('target/wasm32-unknown-unknown/release/infra_mcp_edge.wasm');
const fresh = () => useModule(new WebAssembly.Module(bytes));
const issuer = 'https://fixture.cloudflareaccess.com';
const aud = 'a'.repeat(64);
const owner = 'owner@example.test';
const svc = 'abc123.access';
const resource = 'https://mcp.example.test/mcp';
const now = Math.floor(Date.now() / 1000);

const { publicKey, privateKey } = generateKeyPairSync('rsa', { modulusLength: 2048 });
const other = generateKeyPairSync('rsa', { modulusLength: 2048 });
const jwk = { ...publicKey.export({ format: 'jwk' }), kid: 'k1', alg: 'RS256', use: 'sig' };
const to64 = (x: object) => Buffer.from(JSON.stringify(x)).toString('base64url');
function issue(claims: object, key = privateKey) {
  const data = to64({ alg: 'RS256', typ: 'JWT', kid: 'k1' }) + '.' +
    to64({ iss: issuer, aud: [aud], type: 'app', iat: now - 5, nbf: now - 5, exp: now + 250, ...claims });
  return data + '.' + sign('RSA-SHA256', Buffer.from(data), key).toString('base64url');
}
const userToken = issue({ email: owner, sub: 'user-1' });
const svcToken = issue({ common_name: svc, sub: '' });
// JSON omits undefined nbf; the signed assertion uses the Access service-token wire format.
const providerService = issue({ common_name: svc, sub: '', aud, nbf: undefined,
  iat: now - 5, exp: now + 895, policy_id: 'fixture-policy', fixture_internal: 'unused' });

let jwksCalls = 0;
const fetcher = (async (url: string) => {
  jwksCalls++;
  assert.equal(url, issuer + '/cdn-cgi/access/certs');
  return Response.json({ keys: [jwk] });
}) as unknown as typeof fetch;

const baseEnv: McpEnv = { ISSUER: issuer, AUDIENCE: aud, OWNER: owner, RESOURCE: resource,
  READ_ENABLED: 'true', SERVICE_TOKENS: svc, RATE_LIMIT_PER_MINUTE: '30', RATE_LIMIT_OVERRIDES: `${svc}=3` };
const logs: string[] = [];
const log = (l: string) => { logs.push(l); };

function rpc(token: string | null, body: object, version = '2025-11-25', extra: Record<string, string> = {}) {
  const headers: Record<string, string> = {
    'content-type': 'application/json', accept: 'application/json, text/event-stream',
    'mcp-protocol-version': version, ...extra,
  };
  if (token) headers['cf-access-jwt-assertion'] = token;
  return new Request(resource, { method: 'POST', headers, body: JSON.stringify(body) });
}
const init = (v: string) => ({ jsonrpc: '2.0', id: 1, method: 'initialize',
  params: { protocolVersion: v, capabilities: {}, clientInfo: { name: 'client', version: '1' } } });
const list = { jsonrpc: '2.0', id: 2, method: 'tools/list' };
const status = { jsonrpc: '2.0', id: 3, method: 'tools/call', params: { name: 'get_system_status', arguments: {} } };
async function json(r: Response) { return JSON.parse(await r.text()); }

// Claude Code / Claude Desktop (2025-06-18), Codex and zptah (2025-03-26 / latest).
fresh();
for (const v of ['2025-11-25', '2025-06-18', '2025-03-26']) {
  const r = await handle(rpc(userToken, init(v), v), baseEnv, fetcher, log);
  assert.equal(r.status, 200);
  assert.equal((await json(r)).result.protocolVersion, v);
  const l = await handle(rpc(userToken, list, v), baseEnv, fetcher, log);
  assert.equal(l.status, 200);
  const tools = (await json(l)).result.tools;
  assert.deepEqual(tools.map((t: { name: string }) => t.name), ['get_system_status', 'docker_discovery_summary']);
  assert(tools.every((t: { annotations: { readOnlyHint: boolean } }) => t.annotations.readOnlyHint));
}
assert.equal(jwksCalls, 1, 'JWKS cached per isolate');

// Headless agent: Access forwards the assertion; the raw secret header must be ignored.
const secret = 'fixture-client-secret-value';
{
  const r = await handle(rpc(svcToken, status, '2025-11-25',
    { 'cf-access-client-id': svc, 'cf-access-client-secret': secret }), baseEnv, fetcher, log);
  assert.equal(r.status, 200);
  const text = (await json(r)).result.content[0].text;
  assert.equal(JSON.parse(text).execution_enabled, false);
  const audit = JSON.parse(logs.at(-1)!);
  assert.equal(audit.type, 'mcp_audit');
  assert.equal(audit.client_id, svc);
  assert.equal(audit.client_kind, 'access_service');
  assert.equal(audit.tool, 'get_system_status');
}

// Service token per-client limit (override 3/min; one call already used).
assert.equal((await handle(rpc(svcToken, list), baseEnv, fetcher, log)).status, 200);
assert.equal((await handle(rpc(svcToken, list), baseEnv, fetcher, log)).status, 200);
{
  const r = await handle(rpc(svcToken, list), baseEnv, fetcher, log);
  assert.equal(r.status, 429);
  assert(Number(r.headers.get('retry-after')) >= 1);
  assert.equal(JSON.parse(logs.at(-1)!).outcome, 'rate_limited');
}
assert.equal((await handle(rpc(userToken, list), baseEnv, fetcher, log)).status, 200, 'user budget separate');

// Denials: wrong aud, not allowlisted, forged signature, missing assertion, write tool.
for (const [name, token] of [
  ['wrong_aud', issue({ common_name: svc, sub: '', aud: ['b'.repeat(64)] })],
  ['not_allowlisted', issue({ common_name: 'other.access', sub: '' })],
  ['forged', issue({ email: owner, sub: 'user-1' }, other.privateKey)],
  ['missing', null],
] as const) {
  const r = await handle(rpc(token, list), baseEnv, fetcher, log);
  assert.equal(r.status, 401, name);
  assert.equal(JSON.parse(logs.at(-1)!).client_kind, 'unauthenticated', name);
}
{
  const write = { jsonrpc: '2.0', id: 4, method: 'tools/call', params: { name: 'run_command', arguments: { cmd: 'id' } } };
  const r = await handle(rpc(userToken, write), baseEnv, fetcher, log);
  assert.equal((await json(r)).error.code, -32602);
}

// READ_ENABLED is required verbatim; otherwise 503 without fetching keys.
for (const READ_ENABLED of [undefined, 'false', '1', 'TRUE']) {
  fresh();
  const before = jwksCalls;
  const r = await handle(rpc(userToken, list), { ...baseEnv, READ_ENABLED }, fetcher, log);
  assert.equal(r.status, 503, String(READ_ENABLED));
  assert.equal(jwksCalls, before);
}

// Logs carry client ids but never assertions or secrets.
const all = logs.join('\n');
assert(!all.includes(secret));
for (const t of [userToken, svcToken]) for (const part of t.split('.')) assert(!all.includes(part));

// Capacity is separately gated, including discovery; core output is byte-identical
// when off. Count injected reads, not just returned error messages.
const capacity = { ...status, params: { name: 'get_machine_capacity', arguments: {} } };
const on = { ...baseEnv, CAPACITY_READ_ENABLED: 'true', CAPACITY_CLIENTS: svc };
const aggregate = JSON.parse(readFileSync('fixtures/placement/minevo-audit.json','utf8')).metrics.rows;
const historical = readFileSync('crates/infra-finops-json/src/placement_window.sql','utf8')
  .replace("unixepoch('now')", 'CAST(?1 AS INTEGER)');
let reads = 0;
const fakeRead = async (_db: McpEnv['MACHINES'], sql: string, at: number) => {
  reads++; assert.equal(sql,historical);
  const window = aggregate.map((r: { first:number;last:number;as_of:number }) =>
    ({...r,first:r.first+at-r.as_of,last:r.last+at-r.as_of,as_of:at}));
  return {now:at,latest:[],window};
};
for (const body of [list, status]) {
  const responses = [];
  for (const flag of [undefined, 'false', 'TRUE']) {
    fresh();
    responses.push(await (await handle(rpc(userToken, body),
      {...on,CAPACITY_READ_ENABLED:flag},fetcher,log,fakeRead)).text());
  }
  assert.equal(new Set(responses).size,1);
}
for (const [tok,env] of [
  [userToken,baseEnv], [svcToken,{...on,CAPACITY_CLIENTS:''}],
  [svcToken,{...on,CAPACITY_CLIENTS:'other.access'}],
  [svcToken,{...on,SERVICE_TOKENS:''}], [null,on], [userToken,{...on,READ_ENABLED:'false'}],
] as const) {
  fresh();
  assert(!(await (await handle(rpc(tok,list),env,fetcher,log,fakeRead)).text()).includes('get_machine_capacity'));
  const reply = await json(await handle(rpc(tok,capacity),env,fetcher,log,fakeRead));
  assert(!reply.result);
}
for (const args of [null, [], {unknown:1}, {client_id:svc}, {now:0}]) {
  fresh();
  const bad = {...capacity,params:{...capacity.params,arguments:args}};
  assert.equal((await json(await handle(rpc(userToken,bad),on,fetcher,log,fakeRead))).error.code,-32602);
}
{
  fresh();
  const req=rpc(userToken,capacity);
  const duplicate=JSON.stringify(capacity).replace('"arguments":{}','"arguments":{"x":1},"arguments":{}');
  const bad=new Request(req.url,{method:'POST',headers:req.headers,body:duplicate});
  assert.equal((await json(await handle(bad,on,fetcher,log,fakeRead))).error.code,-32700);
}
assert.equal(reads,0);
for (const tok of [userToken,svcToken,providerService]) {
  fresh();
  const names=(await json(await handle(rpc(tok,list),on,fetcher,log,fakeRead))).result.tools;
  assert.deepEqual(names.at(-1).inputSchema,{type:'object',properties:{},additionalProperties:false});
  const reply=await json(await handle(rpc(tok,capacity),on,fetcher,log,fakeRead));
  assert.equal(reply.result.isError,false);
  const view=JSON.parse(reply.result.content[0].text);
  assert.equal(view.kind,'infra.machine_capacity');
  assert.deepEqual(view.machines.map((m:{machine_id:string})=>m.machine_id),['mac','thinkpad-e480','vps']);
  assert.equal(view.reserved,false); assert.equal(view.execution_authorized,false);
}
assert.equal(reads,3);
console.log('Access service string aud / no nbf / 900s: get_machine_capacity returned the read-only projection');
fresh();
const refused=await json(await handle(rpc(userToken,capacity),on,fetcher,log,
  async()=>{throw Error('PRIVATE_DATABASE_ERROR');}));
assert.equal(refused.result.isError,true);
assert.deepEqual(JSON.parse(refused.result.content[0].text),{error:'capacity_unavailable'});
assert(!logs.join('').includes('PRIVATE_DATABASE_ERROR'));
// The fixed-clock signature corpus predates the measurement epoch accepted by
// placement. Replay it against tools/list; capacity itself is exercised above.
{
  const fixture = JSON.parse(readFileSync('fixtures/migration/mcp-service-tokens.json', 'utf8'));
  const cases: { name: string; accepted: boolean; kind: string; token: string }[] = fixture.cases;
  const service = 'allowed-svc.access';
  const env = { ...on, OWNER: 'fixture@example.test', SERVICE_TOKENS: service, CAPACITY_CLIENTS: service };
  const fixtureKeys: typeof fetch = async url => {
    assert.equal(url, issuer + '/cdn-cgi/access/certs');
    return Response.json({ keys: [fixture.jwk] });
  };
  const clock = mock.method(Date, 'now', () => 100_000_000);
  try {
    fresh();
    for (const c of cases) {
      const r = await handle(rpc(c.token, list), env, fixtureKeys, log, fakeRead);
      assert.equal(r.status, c.accepted ? 200 : 401, c.name);
      const audit = JSON.parse(logs.at(-1)!);
      if (c.accepted) {
        assert((await json(r)).result.tools.some((t: { name: string }) => t.name === 'get_machine_capacity'), c.name);
        assert.equal(audit.client_kind, c.kind === 'service' ? 'access_service' : 'access_user', c.name);
      } else {
        assert.equal(audit.client_kind, 'unauthenticated', c.name);
      }
      console.log('Access assertion %s: HTTP %d', c.name, r.status);
    }
  } finally { clock.mock.restore(); }
}
await import('./capacity.test.ts');
console.log('infra-mcp-dev adapter: %d audit lines, all assertions passed', logs.length);
