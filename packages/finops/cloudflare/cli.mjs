import { collectBilling } from './collector.mjs';

if (process.argv.length !== 3 || process.argv[2] !== '--live') {
  console.error('No requests made. Use --live explicitly after approval, or run node --test packages/finops/cloudflare/collector.test.mjs.');
  process.exitCode = 1;
} else {
  try {
    const report = await collectBilling({
      accountId: process.env.CLOUDFLARE_ACCOUNT_ID,
      token: process.env.CLOUDFLARE_BILLING_TOKEN,
      since: process.env.BILLING_SINCE,
      until: process.env.BILLING_UNTIL
    });
    console.log(JSON.stringify(report, null, 2));
    if (report.status !== 'available') process.exitCode = 2;
  } catch {
    console.error('Collector configuration or execution failed; no secrets or raw errors printed. Check account ID, token and UTC dates.');
    process.exitCode = 1;
  }
}
