<script lang="ts">
  import {demo,money} from '../../lib/demo';
  import MetricTable from '../../lib/MetricTable.svelte';
  const rows=[
    {metric:'Incremental cash target',value:money(demo.policy.incremental_cash_target_usd),evidence:'Policy target · not actual spend'},
    {metric:'Actual invoice',value:money(demo.policy.actual_invoice_usd),evidence:'Unknown · no verified invoice'},
    {metric:'GitHub reported net',value:money(demo.github.reported_net_amount,false),evidence:'Provider units · currency unknown · '+demo.github.period},
    {metric:'GitHub remaining credit',value:money(demo.github.remaining_compute_credit_usd),evidence:'Unknown · not quota'},
    {metric:'Cloudflare subscriptions',value:money(demo.cloudflare.returned_subscription_sum_usd),evidence:'Returned subscription prices only · not invoice'}
  ];
</script>
<svelte:head><title>FinOps · Infrastructure</title></svelte:head>
<div class="page-title"><div><p class="eyebrow">WORKSPACE / FINOPS</p><h1>FinOps</h1><p class="muted">Synthetic snapshot · {demo.as_of_utc} UTC · Not live telemetry</p></div><a class="button" href="/">← Overview</a></div>
<section><h2>Billing & credit evidence</h2><MetricTable label="Billing and credit evidence" {rows}/></section>
<section><h2>Source details</h2><details><summary>GitHub · {demo.github.period}</summary><p>Report {demo.github.status}; usage endpoint {demo.github.usage_endpoint}. Currency and remaining compute credit are unverified.</p></details><details><summary>Cloudflare · usage coverage</summary><p>{demo.cloudflare.since_utc} to {demo.cloudflare.until_exclusive_utc} (exclusive UTC). Usage endpoint {demo.cloudflare.usage_endpoint}. Subscription prices are not usage charges.</p></details></section>
<div class="notice"><strong>Budget guard</strong><span>No verified quota or invoice. New jobs are blocked.</span></div>
