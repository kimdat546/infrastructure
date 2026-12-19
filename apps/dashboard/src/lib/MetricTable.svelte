<script lang="ts">
  let { label, rows }: {label:string;rows:{metric:string;value:string;evidence:string}[]}=$props();
  let filter=$state('');
  let ascending=$state<boolean|null>(null);
  let visible=$derived.by(()=>{const list=rows.filter(r=>[r.metric,r.value,r.evidence].some(v=>v.toLowerCase().includes(filter.toLowerCase())));return ascending===null?list:list.sort((a,b)=>a.metric.localeCompare(b.metric)*(ascending?1:-1));});
</script>
<div class="table-tools"><label>Filter <input type="search" bind:value={filter} placeholder="Search metrics" /></label><span class="muted">{visible.length} / {rows.length} rows</span></div>
<p class="table-hint muted">Scroll the table horizontally to see all evidence.</p>
<!-- svelte-ignore a11y_no_noninteractive_tabindex (Scrollable table region must be keyboard reachable.) -->
<div class="table-scroll" tabindex="0" role="region" aria-label={label}>
<table><caption class="sr-only">{label}</caption><thead><tr><th scope="col" aria-sort={ascending===null?'none':ascending?'ascending':'descending'}><button class="sort" onclick={()=>ascending=ascending===null?true:!ascending}>Metric {ascending===null?'↕':ascending?'↑':'↓'}</button></th><th scope="col">Value</th><th scope="col">Evidence</th></tr></thead><tbody>{#each visible as row (row.metric)}<tr><th scope="row">{row.metric}</th><td class="mono" class:unknown={row.value==='Unknown'}>{row.value}</td><td class="muted">{row.evidence}</td></tr>{:else}<tr><td colspan="3">No matching metrics.</td></tr>{/each}</tbody></table>
</div>
