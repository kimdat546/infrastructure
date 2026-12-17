import { collectGitHubBilling } from './collector.mjs';

if (process.argv.length !== 3 || process.argv[2] !== '--live') {
  console.error('No network requests made. Explicit --live required after approval.');
  process.exitCode = 1;
} else {
  try {
    const r = await collectGitHubBilling({username:process.env.GITHUB_BILLING_USERNAME,token:process.env.GITHUB_BILLING_TOKEN,year:process.env.GITHUB_BILLING_YEAR,month:process.env.GITHUB_BILLING_MONTH});
    console.log(JSON.stringify(r,null,2));
    if(r.status !== 'available') process.exitCode=2;
  } catch {
    console.error('GitHub collector configuration or execution failed. No raw error printed.');
    process.exitCode=1;
  }
}
