<script lang="ts">
  import {onMount} from 'svelte';
  import {extra} from './operations';
  import {decodeStorage,storageReasons,type StorageDay} from './storage-evidence';
  let days=$state<StorageDay[]>([]);
  let status=$state('Loading records…');
  let selected=$state(1);
  const labels=['D1 rows read','D1 rows written','R2 operations'];
  const value=(x:number|null)=>x===null?'Unknown':x.toLocaleString('en-US');
  const date=(x:number)=>new Date(x*1000).toISOString();
  const max=$derived(Math.max(1,...days.map(d=>d[selected])));
  onMount(()=>{
    const c=new AbortController();
    const timer=setTimeout(()=>c.abort(),27000);
    extra('storage',c.signal).then(data=>{
      const evidence=decodeStorage(data,Math.floor(Date.now()/1000));
      if(evidence.status==='unknown'){status='Unknown · '+storageReasons[evidence.reason];return;}
      days=evidence.days;
    }).catch(()=>status='Unknown · Storage analytics unavailable.').finally(()=>clearTimeout(timer));
    return ()=>{clearTimeout(timer);c.abort();};
  });
</script>
<section aria-label="Storage analytics">
    <header><h2>Storage analytics</h2>
      <select aria-label="Storage metric" bind:value={selected}>
        {#each labels as label,i}<option value={i+1}>{label}</option>{/each}
      </select>
    </header>
    {#if days.length}
      <p><strong>{value(days.reduce((s,d)=>s+d[selected],0))}</strong> {labels[selected-1]} · 7 days</p>
      <p class="muted">{date(days[0][0]).slice(0,10)} – {date(days[6][0]).slice(0,10)} UTC · Complete days · Cloudflare Analytics API, cached up to one hour</p>
      <ol>
        {#each days as d}
          <li><span>{date(d[0]).slice(5,10)}</span>
            <div aria-hidden="true"><i style:width={100*d[selected]/max+'%'}></i></div>
            <span>{value(d[selected])}</span></li>
        {/each}
      </ol>
      <p class="muted">Cloudflare estimates. Operation counts do not establish billed usage or storage size.</p>
    {:else}<p>{status}</p>{/if}
</section>
<style>
  section{border:1px solid var(--border);border-radius:8px;background:var(--surface);padding:14px}
  header{display:flex;justify-content:space-between;align-items:center;flex-wrap:wrap;gap:8px}
  h2{margin:0}strong{font-size:22px}p{margin:8px 0}
  ol{list-style:none;padding:0;display:grid;gap:9px}
  li{display:grid;grid-template-columns:46px 1fr minmax(62px,auto);gap:10px;align-items:center;font-size:13px;font-variant-numeric:tabular-nums}
  li span:last-child{text-align:right}li div{background:var(--canvas);border-radius:2px}
  i{display:block;height:14px;background:var(--primary);border-radius:2px}
</style>
