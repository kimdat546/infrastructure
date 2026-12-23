<script lang="ts">
  import AuditLog from './AuditLog.svelte';
  import {onMount} from 'svelte';
  import {extra,observations,type Observation} from './operations';
  import {decodeStorage,storageReasons,type StorageDay} from './storage-evidence';
  import type {Snapshot} from './private-api';
  let {activity,snapshot}:{activity:boolean;snapshot:Snapshot}=$props();
  let readings=$state<Observation[]>([]);
  let days=$state<StorageDay[]>([]);
  let status=$state('Loading records…');
  let selected=$state(1);
  const labels=['D1 rows read','D1 rows written','R2 operations'];
  const value=(x:number|null)=>x===null?'Unknown':x.toLocaleString('en-US');
  const date=(x:number)=>new Date(x*1000).toISOString();
  const max=$derived(Math.max(1,...days.map(d=>d[selected])));
  onMount(()=>{
    const now=Math.floor(Date.now()/1000);
    // v4+ already carries the same account reading. Keep the separate read for older schemas.
    if(activity && 'traffic' in snapshot){
      const {requests,errors}=snapshot.traffic.account;
      try{readings=observations([[snapshot.observed_unix,requests,errors]],now);}
      catch{status='Additional records unavailable';}
      return;
    }
    const c=new AbortController();
    const timer=setTimeout(()=>c.abort(),activity?5000:27000);
    extra(activity?'activity':'storage',c.signal).then(data=>{
      if(activity)readings=observations(data,now);
      else {
        const evidence=decodeStorage(data,Math.floor(Date.now()/1000));
        if(evidence.status==='unknown'){status='Unknown · '+storageReasons[evidence.reason];return;}
        days=evidence.days;
      }
      status='No records available';
    }).catch(()=>status=activity?'Additional records unavailable':'Unknown · Storage analytics unavailable.').finally(()=>clearTimeout(timer));
    return ()=>{clearTimeout(timer);c.abort();};
  });
</script>
{#if activity}<AuditLog/>{/if}
<section aria-label={activity?'Latest provider reading':'Storage analytics'}>
  {#if activity}
    <h2>Latest provider reading</h2>
    <p class="muted">Most recent successful live read (refreshed at most hourly). Estimated account requests since UTC midnight through the last complete minute. Failed attempts are absent.</p>
    {#if readings.length}
      <div class="table-scroll"><table aria-label="Latest provider reading">
        <thead><tr><th scope="col">Collected (UTC)</th><th scope="col">Worker requests</th><th scope="col">Errors</th></tr></thead>
        <tbody>{#each readings as row}
          <tr><th scope="row">{date(row[0]).slice(0,19).replace('T',' ')}</th><td class="mono">{value(row[1])}</td><td class="mono">{value(row[2])}</td></tr>
        {/each}</tbody>
      </table></div>
    {:else}<p>{status}</p>{/if}
  {:else}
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
  {/if}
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
