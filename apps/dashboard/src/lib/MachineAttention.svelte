<script lang="ts">
  import {reading,type Sample} from './machine';
  import type {Snapshot} from './private-api';
  import {machineSignals,machineFlags,workersFlags,names,roster} from './dashboard-health';
  import {age,ict} from './dashboard-time';
  let {remote,now,snapshot,message}:{remote:Sample[];now:number;snapshot:Snapshot;message:string}=$props();
  const flags=$derived(roster.map(id=>({name:names[id],...machineFlags(remote.find(s=>s.node===id),now)})));
  const worker=$derived(workersFlags(snapshot,now));
  const groups=$derived([...flags,{name:'Workers',...worker}]);
</script>
<section aria-label="Machine status">
  <header><h2>Machine status</h2><a href="/machines/">View machines →</a></header>
  <div class="status-grid">{#each roster as id}
    {@const s=remote.find(x=>x.node===id)}
    <article><strong>{names[id]}</strong>
    {#if s && s.observed<=now}{@const h=machineSignals(reading(s),now)}<b class:warning={h.stale}>{h.stale?'Stale':'Reporting'}</b>
      <small>{ict(s.observed)} · {age(s.observed,now)}</small>
    {:else}<b>Unknown</b><small>{s?'Sample ahead of clock':message==='Checking telemetry…'?message:'No confirmed sample'}</small>{/if}
    </article>{/each}</div>
</section>
<section class="attention" aria-label="Needs attention"><h2>Needs attention</h2>
  {#if groups.some(g=>g.issues.length)}<p class="muted">Resource warnings describe the last measured sample, not a live check.</p><ul>{#each groups as g}{#each g.issues as reason}<li><strong>{g.name}</strong> · {reason}</li>{/each}{/each}</ul>
  {:else}<p>{groups.some(g=>g.missing.length)?'No alerts in available evidence. Coverage is incomplete.':'No issues detected in the measured signals.'}</p>{/if}
  {#if groups.some(g=>g.missing.length)}<p class="muted"><strong>Unknown:</strong> {groups.filter(g=>g.missing.length).map(g=>g.name+' ('+g.missing.join(', ')+')').join(' · ')}</p>{/if}
  {#each flags as f}{#if f.note}<small>{f.note}</small>{/if}{/each}
</section>
<style>
  header{display:flex;align-items:center;justify-content:space-between;gap:8px;flex-wrap:wrap}
  .status-grid{display:grid;grid-template-columns:repeat(auto-fit,minmax(min(180px,100%),1fr));gap:8px}
  article,.attention{border:1px solid var(--border);border-radius:8px;padding:12px;background:var(--surface)}
  .attention h2{margin:0}.attention p{margin-bottom:0}
  article{display:grid;gap:3px}small{color:var(--muted)}b{font-size:13px}.warning{color:var(--warn)}
</style>
