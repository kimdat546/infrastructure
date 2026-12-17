import { collectGitHubBilling } from '../packages/finops/github/collector.mjs';
import { collectBilling } from '../packages/finops/cloudflare/collector.mjs';
import { collectFinops } from '../packages/finops/collector.mjs';

// Synthetic inputs only. Every request uses injected fake transport.
export async function generateFinopsParity(gh, cf, combined) {
  const now = new Date('2026-12-17T00:00:00Z');
  const g = { username: 'fixture-user', token: 'fixture-secret', year: 2026, month: 12, now };
  const c = { accountId: '0'.repeat(32), token: 'fixture-secret', since: '2026-12-15', until: '2026-12-17', now };
  const response = (status, body, link = null) => ({ ok: status >= 200 && status < 300, status, headers: { get: key => key === 'link' ? link : null }, json: async () => body });
  const row = { date: '2026-12-15', product: 'actions', sku: 'linux', unitType: 'minutes', quantity: 2, grossAmount: 0.02, discountAmount: 0.02, netAmount: 0 };
  const cases = [];
  const check = (condition, name) => { if (!condition) throw Error('Reference invariant failed: ' + name); };
  for (const [name, status, rows, link] of [
    ['known_zero', 200, [row], null],
    ['missing_amount', 200, [{ ...row, netAmount: null }], null],
    ['empty', 200, [], null],
    ['paginated', 200, [row], '<https://example.invalid/next>; rel="next"'],
    ['denied', 403, [], null],
    ['wrong_month', 200, [{ ...row, date: '2026-11-30' }], null],
  ]) {
    const input = { status, rows, link };
    const report = await gh(g, { signalFactory: () => undefined, fetcher: async url => url.includes('/summary') ? response(403, {}) : response(status, { usageItems: rows }, link) });
    const e = report.endpoints.usage;
    const expected = { status: report.status, endpoint_status: e.status, coverage: e.data?.coverage_status ?? null, totals: report.reported_metered_totals, returned_rows_totals: e.data?.returned_rows_totals ?? null, currency: e.data?.amount_currency ?? null, quota: report.quota_baseline_complete, remaining_credit: report.remaining_compute_credit_usd, invoice: report.actual_invoice_total_usd };
    check(expected.quota === false && expected.remaining_credit === null && expected.invoice === null && expected.currency === null, name);
    check(name === 'known_zero' ? expected.totals?.net_amount === 0 && expected.status === 'available' : expected.totals === null && expected.status === 'partial', name);
    cases.push({ provider: 'github', name, input, expected });
  }
  const ts = Date.parse(c.since) / 1000;
  const day = { ts, workersRequests: 0, workersKVReads: 1 };
  const next = { ...day, ts: ts + 86400 };
  for (const [name, status, result] of [
    ['known_zero', 200, { data: [day, next], rows: 2 }],
    ['missing_day', 200, { data: [day], rows: 1 }],
    ['missing_metric', 200, { data: [day, { ts: next.ts }], rows: 2 }],
    ['duplicate', 200, { data: [day, day], rows: 2 }],
    ['truncated', 200, { data: [day, next], rows: 3 }],
    ['invalid_count', 200, { data: [day, next], rows: 1 }],
    ['denied', 403, null],
  ]) {
    const report = await cf(c, { signalFactory: () => undefined, fetcher: async url => {
      if (url.includes('/billing/usage?')) return response(status, { success: true, result });
      if (url.endsWith('/subscriptions')) return response(200, { success: true, result: [{ currency: 'USD', price: 0 }], result_info: { total_count: 1 } });
      return response(200, { success: true, result: url.includes('/history') ? [] : {} });
    }});
    const e = report.endpoints.usage;
    const expected = { status: report.status, endpoint_status: e.status, coverage_complete: e.data?.coverage_complete ?? null, invalid_rows: e.data?.unexpected_or_duplicate_rows ?? null, truncated: e.data?.truncated ?? null, days: e.data?.days.map(d => ({ ts: d.ts, workersRequests: d.metrics.workersRequests, workersKVReads: d.metrics.workersKVReads })) ?? null, returned_subscription_sum_usd: report.endpoints.subscriptions.data.returned_price_sum_usd, quota: report.quota_baseline_complete, invoice: report.actual_invoice_total_usd };
    check(expected.quota === false && expected.invoice === null && expected.returned_subscription_sum_usd === 0, name);
    check(name === 'known_zero' ? expected.status === 'available' && expected.days[0].workersRequests === 0 : expected.status === 'partial', name);
    if (name === 'missing_metric') check(expected.coverage_complete === true && expected.days[1].workersRequests === null, name);
    if (name === 'missing_day') check(expected.days[1].workersRequests === null && expected.coverage_complete === false, name);
    cases.push({ provider: 'cloudflare', name, input: { status, result }, expected });
  }
  for (const name of ['both_available', 'one_unavailable', 'not_configured']) {
    const r = await combined({ github: name === 'not_configured' ? null : {}, cloudflare: {}, now }, { githubCollector: async () => { if (name === 'one_unavailable') throw Error('synthetic'); return { provider: 'github', status: 'available' }; }, cloudflareCollector: async () => ({ provider: 'cloudflare', status: 'available' }) });
    const expected = { status: r.status, github_status: r.providers.github.status, cloudflare_status: r.providers.cloudflare.status, quota: r.quota_baseline_complete, spending_guard_verified: r.spending_guard_verified, new_jobs_allowed: r.new_potentially_billable_jobs_allowed, invoice: r.actual_total_invoice_usd };
    check(expected.quota === false && expected.spending_guard_verified === false && expected.new_jobs_allowed === false && expected.invoice === null, name);
    check(expected.status === (name === 'both_available' ? 'available' : 'partial'), name);
    cases.push({ provider: 'combined', name, input: { scenario: name }, expected });
  }
  return { schema_version: 1, source: 'synthetic JavaScript reference projection, not live provider data', cases };
}
if (process.argv[1] && import.meta.url === new URL('file://' + process.argv[1]).href) {
  process.stdout.write(JSON.stringify(await generateFinopsParity(collectGitHubBilling, collectBilling, collectFinops), null, 2) + '\n');
}
