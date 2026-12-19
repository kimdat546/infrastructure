// Native Node test runner; minimal local types avoid adding a runtime dependency.
declare function require(name: string): unknown;
declare const process: { env: Record<string, string | undefined> };
const { test } = require('node:test') as { test(name: string, run: () => void): void };
const assert = require('node:assert/strict') as {
  equal(actual: unknown, expected: unknown): void;
  deepEqual(actual: unknown, expected: unknown): void;
  match(actual: string, expected: RegExp): void;
  doesNotMatch(actual: string, expected: RegExp): void;
  throws(run: () => unknown, expected?: RegExp): void;
  ok(value: unknown, message?: string): void;
};
const fs = require('node:fs') as { readFileSync(path: string, encoding: 'utf8'): string };
const { projectSnapshot, renderOverview } = require('./overview.js') as typeof import('./overview');
const fixture = () => ({
  as_of_ict: '2026-12-18',
  cloudflare: { observed: { workers: ['a'], d1: [], r2: [], zones: [], pages: [], returned_subscription_sum_usd: 0 }, usage_probe: { http: 403 }, actual_invoice_usd: null },
  vercel: { projects: ['b'], billing_probe: { http: 404 }, actual_invoice_usd: null },
  github: { current_remaining_compute_usd: null, historical_snapshot: { as_of_ict: '2026-12-17 19:25', remaining_compute_usd: 17.8 } },
  docker: { current_eligible_credit_usd: null, historical_snapshot: { as_of_ict: '2026-12-17 19:30', available_credit_usd: 185.35 } },
  policy: { incremental_cash_target_usd: 0, actual_incremental_cash_cost_usd: null },
});
test('known zero is distinct from unknown and historic credit', () => {
  const v = projectSnapshot(fixture());
  assert.equal(v.resources[1].value, '0');
  assert.deepEqual(v.finances.map(r => r.value), ['$0.00', 'Unknown', '$0.00', 'Unknown', 'Unknown', 'Unknown', '$17.80', 'Unknown', '$185.35']);
  assert.match(v.finances[6].evidence, /Owner snapshot/);
  assert.match(v.notes.join(' '), /HTTP 403.*HTTP 404/);
});
test('missing, malformed, duplicate and invalid values fail closed', () => {
  const mutations: ((x: ReturnType<typeof fixture>) => void)[] = [x => Reflect.deleteProperty(x.cloudflare.observed, 'd1'), x => x.vercel.projects.push('b'), x => (x.github as Record<string, unknown>).current_remaining_compute_usd = '0', x => (x.policy as Record<string, unknown>).actual_incremental_cash_cost_usd = -1, x => x.as_of_ict = '2026-02-30', x => x.docker.historical_snapshot.as_of_ict = '2026-12-17 25:00', x => x.cloudflare.usage_probe.http = 0];
  for (const mutate of mutations) {
    const x = fixture(); mutate(x); assert.throws(() => projectSnapshot(x), /Invalid/);
  }
});
test('renderer escapes all view data, has no execution controls', () => {
  const v = projectSnapshot(fixture()); v.notes.push('<script>alert(1)</script>');
  const html = renderOverview(v);
  assert.match(html, /&lt;script&gt;alert\(1\)&lt;\/script&gt;/);
  assert.doesNotMatch(html, /<script|<button|<form|https?:\/\//);
  assert.match(html, /not live telemetry/);
  assert.match(html, /<th scope="row">/);
});
if (process.env.OVERVIEW_REPORT) test('repository report renders and preserves baseline evidence', () => {
  const v = projectSnapshot(JSON.parse(fs.readFileSync(process.env.OVERVIEW_REPORT!, 'utf8')));
  assert.deepEqual(v.resources.map(r => r.value), ['9', '7', '5', '4', '1', '7']);
  assert.equal(v.finances[1].value, 'Unknown');
  assert.equal(v.finances[6].value, '$17.80');
  assert.equal(v.finances[8].value, '$185.35');
  assert.match(renderOverview(v), /READ ONLY/);
});

export {};
