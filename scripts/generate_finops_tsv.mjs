// Produce Rust test data from the verified synthetic JS oracle, not provider traffic.
import fs from 'node:fs';
const fixture = JSON.parse(fs.readFileSync(new URL('../fixtures/migration/finops-parity.json', import.meta.url)));
const atom = x => x === null || x === undefined ? '~' : String(x);
const amounts = a => a === null ? '~' : [a.gross_amount, a.discount_amount, a.net_amount].map(atom).join(',');
const days = d => d === null ? '~' : d.map(r => [r.ts, r.workersRequests, r.workersKVReads].map(atom).join(',')).join(';');
const result = fixture.cases.map(({provider, name, input: i, expected: e}) => {
  if (provider === 'github') return [provider, name, i.status, i.link !== null, i.rows.map(r => [r.date,r.product,r.sku,r.unitType,r.quantity,r.grossAmount,r.discountAmount,r.netAmount].map(atom).join(',')).join(';'), e.status,e.endpoint_status,atom(e.coverage),amounts(e.totals),amounts(e.returned_rows_totals),e.quota,atom(e.remaining_credit),atom(e.invoice),atom(e.currency)];
  if (provider === 'cloudflare') return [provider,name,i.status,atom(i.result?.rows),days(i.result?.data ?? null),e.status,e.endpoint_status,atom(e.coverage_complete),atom(e.invalid_rows),atom(e.truncated),days(e.days),atom(e.returned_subscription_sum_usd),e.quota,atom(e.invoice)];
  if (provider === 'combined') return [provider,name,i.scenario,e.status,e.github_status,e.cloudflare_status,e.quota,e.spending_guard_verified,e.new_jobs_allowed,atom(e.invoice)];
  throw Error('unknown fixture provider');
});
process.stdout.write(result.map(r => r.join('\t')).join('\n')+'\n');
