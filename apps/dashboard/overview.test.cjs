const { test } = require('node:test');
const assert = require('node:assert/strict');
const { projectSnapshot, renderOverview } = require(process.env.OVERVIEW_MODULE);
const fs = require('node:fs');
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
  for (const mutate of [x => delete x.cloudflare.observed.d1, x => x.vercel.projects.push('b'), x => x.github.current_remaining_compute_usd = '0', x => x.policy.actual_incremental_cash_cost_usd = -1, x => x.as_of_ict = '2026-02-30', x => x.docker.historical_snapshot.as_of_ict = '2026-12-17 25:00', x => x.cloudflare.usage_probe.http = 0]) {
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
  const v = projectSnapshot(JSON.parse(fs.readFileSync(process.env.OVERVIEW_REPORT, 'utf8')));
  assert.deepEqual(v.resources.map(r => r.value), ['9', '7', '5', '4', '1', '7']);
  assert.equal(v.finances[1].value, 'Unknown');
  assert.equal(v.finances[6].value, '$17.80');
  assert.equal(v.finances[8].value, '$185.35');
  assert.match(renderOverview(v), /READ ONLY/);
});
