<script lang="ts">
  import MetricTable from './MetricTable.svelte';
  import { demo } from './demo';
  import type { Section } from './sections';
  let { section }: { section: Section } = $props();
</script>
<svelte:head><title>{section.title} · Infrastructure</title></svelte:head>
<div class="page-title">
  <div>
    <p class="eyebrow">WORKSPACE / {section.title.toUpperCase()}</p>
    <h1>{section.title}</h1>
    <p class="muted">{section.description}</p>
    <p class="muted">Synthetic preview · {demo.as_of_utc} UTC · Not live telemetry</p>
  </div>
  <a class="button" href="/">← Overview</a>
</div>
<div class="notice">
  <strong>Read-only · Locked</strong>
  <span id="blocked-reason">{section.blockedReason}</span>
  <button disabled aria-describedby="blocked-reason">{section.blockedAction}</button>
</div>
<section><h2>{section.heading}</h2><MetricTable label={section.heading} rows={section.rows}/></section>
<section><h2>Records</h2><div class="empty"><strong>{section.emptyTitle}</strong><p class="muted">{section.emptyText}</p></div></section>
<section><h2>Evidence requirements</h2>
  {#each section.details as detail (detail.title)}
    <details><summary>{detail.title}</summary><p>{detail.text}</p></details>
  {/each}
</section>
