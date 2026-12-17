<script lang="ts">
  import {demo,money} from '../lib/demo';
  import MetricTable from '../lib/MetricTable.svelte';
  const rows=[
    {metric:'Incremental cash target',value:money(demo.policy.incremental_cash_target_usd),evidence:'Policy target · not actual spend'},
    {metric:'Actual invoice',value:money(demo.policy.actual_invoice_usd),evidence:'No invoice evidence'},
    {metric:'GitHub remaining compute credit',value:money(demo.github.remaining_compute_credit_usd),evidence:'Quota not verified'}
  ];
</script>
<svelte:head><title>Overview · Infrastructure</title></svelte:head>
<div class="page-title"><div><p class="eyebrow">WORKSPACE / OVERVIEW</p><h1>Infrastructure overview</h1><p class="muted">Synthetic snapshot · {demo.as_of_utc} UTC · Not live telemetry</p></div><a class="button primary" href="/finops/">View FinOps →</a></div>
<div class="notice"><strong>Read-only · Execution locked</strong><span>Quota is not verified. This preview cannot authorize a build or deployment.</span><button disabled>Run build</button></div>
<section><h2>Cost & quota</h2><MetricTable label="Cost and quota" {rows}/></section>
<section><h2>Provider coverage</h2>
<!-- svelte-ignore a11y_no_noninteractive_tabindex (Scrollable table region must be keyboard reachable.) -->
<div class="table-scroll" role="region" tabindex="0" aria-label="Provider coverage"><table><thead><tr><th scope="col">Provider</th><th scope="col">Report status</th><th scope="col">Usage endpoint</th><th scope="col">Source</th></tr></thead><tbody><tr><th scope="row">GitHub</th><td><span class="status good">● {demo.github.status}</span></td><td>{demo.github.usage_endpoint}</td><td class="muted">Synthetic API response</td></tr><tr><th scope="row">Cloudflare</th><td><span class="status warn">◐ {demo.cloudflare.status}</span></td><td>{demo.cloudflare.usage_endpoint}</td><td class="muted">Synthetic API response</td></tr></tbody></table></div></section>
<section><h2>Activity</h2><div class="empty"><strong>No live events</strong><p class="muted">Provider connections, machines and activity ingestion are not connected in this demo.</p></div></section>
