import { collectFinops } from './collector.mjs';

if (process.argv.length !== 3 || process.argv[2] !== '--live') {
  console.error('No network requests made. Explicit --live required after approval.');
  process.exitCode=1;
} else {
  try {
    const r=await collectFinops({
      github:{username:process.env.GITHUB_BILLING_USERNAME,token:process.env.GITHUB_BILLING_TOKEN,year:process.env.GITHUB_BILLING_YEAR,month:process.env.GITHUB_BILLING_MONTH},
      cloudflare:{accountId:process.env.CLOUDFLARE_ACCOUNT_ID,token:process.env.CLOUDFLARE_BILLING_TOKEN,since:process.env.BILLING_SINCE,until:process.env.BILLING_UNTIL}
    });
    console.log(JSON.stringify(r,null,2));
    if(r.status!=='available')process.exitCode=2;
  } catch {
    console.error('FinOps collection failed; no raw errors printed.');
    process.exitCode=1;
  }
}
